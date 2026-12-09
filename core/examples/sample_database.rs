// Bismillah
//
// sample_database.rs - Ozden DB
// Makes the sample database of the app (tools/sample-database.sql, as Try a sample makes it) at a path: the
// sample-shop.sqlite of a release (build.yml). A file that is there is never written over.
//     cargo run -p ozden-db-core --example sample_database -- sample-shop.sqlite
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use std::error::Error;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("the path of the new file, Ex: sample-shop.sqlite")?;
    let file = PathBuf::from(path);
    ozden_db_core::create_sample_sqlite_file(&file)?;
    println!("{}", file.display());
    Ok(())
}
