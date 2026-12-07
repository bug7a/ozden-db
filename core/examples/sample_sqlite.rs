// Bismillah
//
// sample_sqlite.rs - Ozden DB
// Makes the SQLite file to try the app with: .test-sqlite/shop.sqlite of the project, made anew from
// tools/sample-shop-sqlite.sql. Run by tools/test-sqlite.sh (tools\test-sqlite.ps1 on Windows):
//     cargo run -p ozden-db-core --example sample_sqlite
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use std::error::Error;
use std::fs;
use std::path::Path;

// WHY no path from outside: it deletes the file it makes again, so it never deletes a SQLite file of the person
const FOLDER: &str = ".test-sqlite";
const FILE_NAME: &str = "shop.sqlite";
const SAMPLE: &str = "tools/sample-shop-sqlite.sql";
// The files SQLite keeps beside a database while it is open
const SIDE_FILES: [&str; 3] = ["-wal", "-shm", "-journal"];

fn main() -> Result<(), Box<dyn Error>> {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("the folder of the project")?;
    let sql = fs::read_to_string(project.join(SAMPLE))?;
    let folder = project.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let file = folder.join(FILE_NAME);
    for side in std::iter::once("").chain(SIDE_FILES) {
        let path = folder.join(format!("{FILE_NAME}{side}"));
        if path.exists() {
            // WHY a text: Windows does not delete a file the app has open
            fs::remove_file(&path).map_err(|error| {
                format!(
                    "{} is not deleted (is it open in the app?): {error}",
                    path.display()
                )
            })?;
        }
    }
    let connection = rusqlite::Connection::open(&file)?;
    connection.execute_batch(&sql)?;
    println!("{}", file.display());
    Ok(())
}
