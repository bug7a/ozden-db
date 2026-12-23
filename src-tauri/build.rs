// Bismillah
//
// build.rs - Tauri Starter v0.1 (OzdenUI for Tauri)
// Runs before the app is compiled: Tauri reads tauri.conf.json and capabilities/ here.
//
// Started Date: November 2026
// Webpage: https://bug7a.github.io/ozdenui-tauri-template/
//
// Copyright 2020-2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

fn main() {
    // WHY: the icons are read while compiling, but cargo does not watch them: without this line a new icon stays out of
    // the app until a file of the code changes
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
