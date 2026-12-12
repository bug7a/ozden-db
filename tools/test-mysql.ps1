# Bismillah
#
# test-mysql.ps1 - Ozden DB
# The test server of the project on Windows (the twin of test-mysql.sh): a MySQL of its own, only for trying the app
# and for its checks: its own data folder (.test-mysql\, not in git), port 3307, user root without a password, only
# 127.0.0.1. It never touches another MySQL server of the computer (a service on port 3306) or its databases.
#
#     powershell -ExecutionPolicy Bypass -File tools\test-mysql.ps1 start    the data folder the first time, the server, the sample data
#     ... stop | status | seed (tools\sample-shop.sql again) | sql (a mysql prompt) | reset (stops it, deletes its data)
#
# MySQL: the ZIP of MySQL 8.4 (https://dev.mysql.com/downloads/mysql/, "Windows (x86, 64-bit), ZIP Archive")
# unpacked anywhere: MYSQL_BIN=<its bin folder>, or its bin folder in PATH, or an installed MySQL Server 8.4.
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
$Folder = Join-Path $Project ".test-mysql"
$Data = Join-Path $Folder "data"
$Log = Join-Path $Folder "server.log"
$PidFile = Join-Path $Folder "server.pid"
$Port = 3307
$Seed = Join-Path $Project "tools\sample-shop.sql"
$StartWait = 30 # seconds

function Find-Bin {
    if ($env:MYSQL_BIN) { return $env:MYSQL_BIN }
    $onPath = Get-Command mysqld.exe -ErrorAction SilentlyContinue
    if ($onPath) { return (Split-Path -Parent $onPath.Source) }
    foreach ($version in "8.4", "9.5", "9.4", "8.0") {
        $folder = Join-Path $env:ProgramFiles "MySQL\MySQL Server $version\bin"
        if (Test-Path (Join-Path $folder "mysqld.exe")) { return $folder }
    }
    Write-Output "mysqld.exe is not found: set MYSQL_BIN to the bin folder of MySQL (see the top of this file)."
    exit 1
}

$Bin = Find-Bin

function Invoke-Client {
    # WHY the character set: without it the Turkish letters of the sample are saved wrong ("Ayse" with a broken s)
    & "$Bin\mysql.exe" --no-defaults --protocol=TCP -h 127.0.0.1 -P $Port -u root --default-character-set=utf8mb4 @args
}

function Test-Running {
    Invoke-Client -e "SELECT 1" 2>&1 | Out-Null
    return ($LASTEXITCODE -eq 0)
}

function Initialize-Data {
    if (Test-Path $Data) { return }
    New-Item -ItemType Directory -Force -Path $Folder | Out-Null
    Write-Output "Making the data folder: $Data"
    # WHY --no-defaults: a my.ini of an installed MySQL (its port, its data folder) must not apply
    & "$Bin\mysqld.exe" --no-defaults --initialize-insecure "--datadir=$Data" "--log-error=$Log"
}

function Start-Server {
    if (Test-Running) { Write-Output "The test server runs (port $Port)."; return }
    $isNew = -not (Test-Path $Data)
    Initialize-Data
    $line = "`"$Bin\mysqld.exe`" --no-defaults `"--datadir=$Data`" --port=$Port --bind-address=127.0.0.1 --mysqlx=OFF --skip-log-bin " +
        "`"--pid-file=$PidFile`" `"--log-error=$Log`""
    # WHY Win32_Process and not Start-Process: a program started in an SSH session ends with that session, and the
    # server must keep running after it; ShowWindow 0: no console window on the screen
    $startup = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{ ShowWindow = [uint16]0 }
    $made = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $line; ProcessStartupInformation = $startup }
    if ($made.ReturnValue -ne 0) { Write-Output "mysqld.exe could not be started (Win32_Process: $($made.ReturnValue))."; exit 1 }
    for ($i = 0; $i -lt $StartWait; $i++) {
        if (Test-Running) { break }
        Start-Sleep -Seconds 1
    }
    if (-not (Test-Running)) { Write-Output "The test server did not start: $Log"; exit 1 }
    Write-Output "The test server runs: 127.0.0.1:$Port, user root, no password."
    if ($isNew) { Import-Seed }
}

function Stop-Server {
    if (-not (Test-Running)) { Write-Output "The test server is not running."; return }
    & "$Bin\mysqladmin.exe" --no-defaults --protocol=TCP -h 127.0.0.1 -P $Port -u root --default-character-set=utf8mb4 shutdown
    Write-Output "The test server stopped."
}

function Import-Seed {
    # WHY source and not a pipe: PowerShell 5.1 sends a pipe to a program in another character set
    $path = $Seed -replace "\\", "/"
    Invoke-Client -e "source $path"
    $count = Invoke-Client -N -e "SELECT COUNT(*) FROM shop.customers"
    Write-Output "The sample data is loaded: $count customers."
}

switch ($Command) {
    "start" { Start-Server }
    "stop" { Stop-Server }
    "status" { if (Test-Running) { Write-Output "runs (port $Port)" } else { Write-Output "stopped" } }
    "seed" { Import-Seed }
    "sql" { Invoke-Client }
    "reset" { Stop-Server; Start-Sleep -Seconds 2; Remove-Item -Recurse -Force $Folder; Write-Output "The data folder is deleted." }
    default { Get-Content $PSCommandPath | Select-Object -Skip 7 -First 2; exit 1 }
}
