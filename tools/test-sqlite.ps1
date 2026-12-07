# Bismillah
#
# test-sqlite.ps1 - Ozden DB
# The SQLite file of the project on Windows (the twin of test-sqlite.sh), only for trying the app:
# .test-sqlite\shop.sqlite (not in git), the shop of the test servers (tools\sample-shop-sqlite.sql).
#
#     powershell -ExecutionPolicy Bypass -File tools\test-sqlite.ps1 make    makes the file anew and prints its path
#     ... path | reset (deletes its folder)
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

param([string]$Command = "")

$Project = Split-Path -Parent $PSScriptRoot
$Folder = Join-Path $Project ".test-sqlite"

switch ($Command) {
    # WHY cargo: the SQLite of the app makes it (core\examples\sample_sqlite.rs), no sqlite3.exe is needed
    "make" { Push-Location $Project; cargo run --quiet -p ozden-db-core --example sample_sqlite; $code = $LASTEXITCODE; Pop-Location; exit $code }
    "path" { Write-Output (Join-Path $Folder "shop.sqlite") }
    "reset" { if (Test-Path $Folder) { Remove-Item -Recurse -Force $Folder }; Write-Output "The folder of the SQLite file is deleted." }
    default { Get-Content $PSCommandPath | Select-Object -Skip 6 -First 2; exit 1 }
}
