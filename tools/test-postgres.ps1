# Bismillah
#
# test-postgres.ps1 - Ozden DB
# The PostgreSQL test server of the project on Windows (the twin of test-postgres.sh): a server of its own, only for
# trying the app and for its checks: its own data folder (.test-postgres\, not in git), port 5433, user postgres
# without a password, only 127.0.0.1. It never touches a PostgreSQL server of the computer (a service on port 5432).
#
#     powershell -ExecutionPolicy Bypass -File tools\test-postgres.ps1 start    the data folder the first time, the server, the sample data
#     ... stop | status | seed (tools\sample-shop-postgres.sql again) | sql (a psql prompt) | reset (stops it, deletes its data)
#
# PostgreSQL: the ZIP of PostgreSQL 18 (https://www.enterprisedb.com/download-postgresql-binaries) unpacked anywhere:
# PG_BIN=<its pgsql\bin folder>, or its bin folder in PATH, or an installed PostgreSQL (PGBIN of a GitHub runner too).
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

param([string]$Command = "")

$ErrorActionPreference = "Continue"
$Project = Split-Path -Parent $PSScriptRoot
$Folder = Join-Path $Project ".test-postgres"
$Data = Join-Path $Folder "data"
$Log = Join-Path $Folder "server.log"
$Port = 5433
$Seed = Join-Path $Project "tools\sample-shop-postgres.sql"
$StartWait = 30 # seconds

function Find-Bin {
    if ($env:PG_BIN) { return $env:PG_BIN }
    $onPath = Get-Command pg_ctl.exe -ErrorAction SilentlyContinue
    if ($onPath) { return (Split-Path -Parent $onPath.Source) }
    if ($env:PGBIN -and (Test-Path (Join-Path $env:PGBIN "pg_ctl.exe"))) { return $env:PGBIN }
    foreach ($version in "18", "17", "16") {
        $folder = Join-Path $env:ProgramFiles "PostgreSQL\$version\bin"
        if (Test-Path (Join-Path $folder "pg_ctl.exe")) { return $folder }
    }
    Write-Output "pg_ctl.exe is not found: set PG_BIN to the bin folder of PostgreSQL (see the top of this file)."
    exit 1
}

$Bin = Find-Bin

# WHY UTF8: psql reads the sample in the character set of the client, and the one of a Windows console breaks the
# Turkish letters; the warnings only: the DROP ... IF EXISTS of the sample would print a notice each time
$env:PGCLIENTENCODING = "UTF8"
$env:PGOPTIONS = "-c client_min_messages=warning"

function Invoke-Client {
    & "$Bin\psql.exe" -X -q -v ON_ERROR_STOP=1 -h 127.0.0.1 -p $Port -U postgres @args
}

function Test-Running {
    & "$Bin\pg_isready.exe" -q -h 127.0.0.1 -p $Port 2>&1 | Out-Null
    return ($LASTEXITCODE -eq 0)
}

function Initialize-Data {
    if (Test-Path $Data) { return }
    New-Item -ItemType Directory -Force -Path $Folder | Out-Null
    Write-Output "Making the data folder: $Data"
    # WHY trust: a server of tests, reached only from 127.0.0.1
    & "$Bin\initdb.exe" -D $Data -U postgres --auth=trust -E UTF8 --locale=C --no-instructions | Out-Null
}

function Start-Server {
    if (Test-Running) { Write-Output "The test server runs (port $Port)."; return }
    $isNew = -not (Test-Path $Data)
    Initialize-Data
    # WHY: pg_ctl only adds to the log, and the tests make thousands of errors on purpose: it grew to 1 GB
    Remove-Item $Log -ErrorAction SilentlyContinue
    $line = "`"$Bin\pg_ctl.exe`" start -D `"$Data`" -l `"$Log`" -o `"-p $Port -h 127.0.0.1`""
    # WHY Win32_Process and not pg_ctl here: a program started in an SSH session ends with that session, and the
    # server must keep running after it; ShowWindow 0: no console window on the screen. pg_ctl (not postgres.exe):
    # it drops the rights of an administrator, which PostgreSQL refuses to run with
    $startup = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{ ShowWindow = [uint16]0 }
    $made = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $line; ProcessStartupInformation = $startup }
    if ($made.ReturnValue -ne 0) { Write-Output "pg_ctl.exe could not be started (Win32_Process: $($made.ReturnValue))."; exit 1 }
    for ($i = 0; $i -lt $StartWait; $i++) {
        if (Test-Running) { break }
        Start-Sleep -Seconds 1
    }
    if (-not (Test-Running)) { Write-Output "The test server did not start: $Log"; exit 1 }
    Write-Output "The test server runs: 127.0.0.1:$Port, user postgres, no password."
    if ($isNew) { Import-Seed }
}

function Stop-Server {
    if (-not (Test-Running)) { Write-Output "The test server is not running."; return }
    & "$Bin\pg_ctl.exe" stop -D $Data -m fast | Out-Null
    Write-Output "The test server stopped."
}

function Import-Seed {
    Invoke-Client -d postgres -f $Seed
    if ($LASTEXITCODE -ne 0) { Write-Output "The sample data could not be loaded."; exit 1 }
    $count = Invoke-Client -d shop -At -c "SELECT count(*) FROM customers"
    Write-Output "The sample data is loaded: $count customers."
}

switch ($Command) {
    "start" { Start-Server }
    "stop" { Stop-Server }
    "status" { if (Test-Running) { Write-Output "runs (port $Port)" } else { Write-Output "stopped" } }
    "seed" { Import-Seed }
    "sql" { Invoke-Client -d shop }
    "reset" { Stop-Server; Start-Sleep -Seconds 2; Remove-Item -Recurse -Force $Folder; Write-Output "The data folder is deleted." }
    default { Get-Content $PSCommandPath | Select-Object -Skip 7 -First 2; exit 1 }
}
