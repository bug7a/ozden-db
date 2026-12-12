// Bismillah
//
// new_file.rs - Ozden DB v0.4
// A NEW FILE OF THE APP takes nothing with it: the file it is written into first has a name no other file has, and a
// SQLite database is not made beside the log of an older one.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::DbResult;
use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The number of the last part file, and how many names are tried that other files have
static LAST_PART: AtomicU32 = AtomicU32::new(0);
const PART_TRIES: u32 = 100;
/// The error of a disk that could not write (EIO of macOS and Linux)
const DISK_ERROR: i32 = 5;
/// The files SQLite reads into the database beside them when it opens it
const LOG_ENDINGS: &[&str] = &["-wal", "-journal"];

/// A new file next to path, written before it takes the place of path: "rows.csv.4512-3.part". WHY a name of its own,
/// made only when no file has it: a file of the name "rows.csv.part" may be another's (Firefox downloads into one),
/// and two writes of one file at once (two exports) must not write into the same file
pub fn create_part_file(path: &Path) -> std::io::Result<(PathBuf, File)> {
    let mut tries = 0;
    loop {
        let number = LAST_PART.fetch_add(1, Ordering::Relaxed);
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".{}-{number}.part", std::process::id()));
        let part = PathBuf::from(name);
        match OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(file) => return Ok((part, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists && tries < PART_TRIES => {
                tries += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

/// The written bytes on the disk itself, before the file takes its name: after a power cut a name may stand over bytes that
/// were never written
pub fn write_to_disk(file: &File) -> std::io::Result<()> {
    match file.sync_all() {
        Err(error) if is_not_written(&error) => Err(error),
        _ => Ok(()),
    }
}

// WHY the other errors are none: a disk of the network may not know this order (macOS: "Operation not supported"), and
// the file is whole there
fn is_not_written(error: &Error) -> bool {
    let is_full = matches!(
        error.kind(),
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded
    );
    is_full || (cfg!(unix) && error.raw_os_error() == Some(DISK_ERROR))
}

/// WHY: SQLite reads the log beside a database into it, so the log of an older file would go into the new one of its
/// name. A log is there while another program has the file open, or when one ended in the middle of a write
pub fn check_no_log(path: &Path) -> DbResult<()> {
    for ending in LOG_ENDINGS {
        let mut name = path.as_os_str().to_owned();
        name.push(ending);
        let log = PathBuf::from(name);
        if log.metadata().is_ok_and(|file| file.len() > 0) {
            return Err(format!(
                "There is the log of a database beside {} (a {ending} file): its program has it open, or it ended in the \
                 middle of a write, and SQLite would read that log into the new file. Choose another name.",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_disk_that_does_not_know_the_order_is_no_error() {
        // 45: Operation not supported (a disk of the network), 28: No space left on device
        let is_error = |code| is_not_written(&Error::from_raw_os_error(code));
        assert_eq!([45, 28, 5].map(is_error), [false, true, true]);
    }

    #[test]
    fn a_file_with_a_log_beside_it_is_not_written_over() {
        let name = format!("ozden-db-test-log-{}.sqlite", std::process::id());
        let file = std::env::temp_dir().join(name);
        let log = PathBuf::from(format!("{}-wal", file.display()));
        assert!(check_no_log(&file).is_ok());
        std::fs::write(&log, "").unwrap();
        assert!(check_no_log(&file).is_ok());
        std::fs::write(&log, "a write on its way").unwrap();
        assert!(check_no_log(&file).unwrap_err().contains("-wal"));
        std::fs::remove_file(log).unwrap();
    }
}
