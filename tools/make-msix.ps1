# Bismillah
#
# make-msix.ps1 - Ozden DB
# The MSIX package of the Microsoft Store: ozden-db.exe of a release, msix\AppxManifest.xml (its identity is the one
# Partner Center gave the name), the pictures of msix\Assets (tools/make-msix-icons.sh), LICENSE and
# THIRD-PARTY-NOTICES.txt (tools/make-notices.py). The Store signs the package
# itself: no certificate is needed for it. Needs the Windows SDK (makeappx.exe, makepri.exe).
#
#     powershell -ExecutionPolicy Bypass -File tools\make-msix.ps1 -Exe <ozden-db.exe> -Version 0.4.1 -Out <file.msix>
#     ... -TestPublisher "CN=Ozden DB Test"    a package to try on a computer: the subject of the test certificate
#                                              that signs it (msix.yml), never a package for the Store
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$TestPublisher = ""
)

$ErrorActionPreference = "Stop"
$Project = Split-Path -Parent $PSScriptRoot
$NotReserved = "NotReserved"

# WHY four parts, the last 0: the Store takes no other version for a package (it keeps the last part for itself)
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "The version is x.y.z (Ex: 0.4.1), not: $Version" }
$PackageVersion = "$Version.0"

$Kits = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
$SdkFolder = Get-ChildItem $Kits -Directory -ErrorAction SilentlyContinue |
    Where-Object { Test-Path (Join-Path $_.FullName "x64\makeappx.exe") } |
    Sort-Object { [version]$_.Name } | Select-Object -Last 1
if (-not $SdkFolder) { throw "makeappx.exe of the Windows SDK is not in $Kits" }
$MakeAppx = Join-Path $SdkFolder.FullName "x64\makeappx.exe"
$MakePri = Join-Path $SdkFolder.FullName "x64\makepri.exe"

$Manifest = (Get-Content (Join-Path $Project "msix\AppxManifest.xml") -Raw).Replace("{VERSION}", $PackageVersion)
if ($TestPublisher) {
    # Only the Publisher of Identity: PublisherDisplayName is an element, not an attribute
    $Manifest = ([regex]'Publisher="[^"]*"').Replace($Manifest, 'Publisher="' + $TestPublisher + '"', 1)
} elseif ($Manifest.Contains($NotReserved)) {
    throw "msix\AppxManifest.xml has no identity of Partner Center yet: only a test package (-TestPublisher) can be made"
}

# WHY not GetFullPath: it reads the folder of the process, not the location of PowerShell
$OutPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)

$Work = Join-Path ([System.IO.Path]::GetTempPath()) ("ozden-db-msix-" + [guid]::NewGuid().ToString("N"))
$Layout = Join-Path $Work "layout"
New-Item -ItemType Directory -Path $Layout | Out-Null

function Invoke-Tool([string]$Tool, [string[]]$Arguments) {
    $output = & $Tool @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) {
        $output | Write-Host
        throw "$(Split-Path -Leaf $Tool) failed ($LASTEXITCODE)"
    }
}

try {
    Copy-Item $Exe (Join-Path $Layout "ozden-db.exe")
    Copy-Item (Join-Path $Project "msix\Assets") (Join-Path $Layout "Assets") -Recurse
    # WHY: MIT, BSD and Apache ask for their notices in every copy of the program (tools/make-notices.py)
    Copy-Item (Join-Path $Project "LICENSE") (Join-Path $Layout "LICENSE.txt")
    Copy-Item (Join-Path $Project "NOTICE") (Join-Path $Layout "NOTICE.txt")
    Copy-Item (Join-Path $Project "THIRD-PARTY-NOTICES.txt") (Join-Path $Layout "THIRD-PARTY-NOTICES.txt")
    [System.IO.File]::WriteAllText((Join-Path $Layout "AppxManifest.xml"), $Manifest, (New-Object System.Text.UTF8Encoding $false))

    # WHY resources.pri: Windows finds the picture of each scale and size by it (Assets\Square44x44Logo.scale-200.png...)
    $PriConfig = Join-Path $Work "priconfig.xml"
    Invoke-Tool $MakePri @("createconfig", "/cf", $PriConfig, "/dq", "en-US", "/pv", "10.0.0", "/o")
    # WHY without <packaging>: it puts the pictures of 200 % in a file of their own (resources.scale-200.pri) for a
    # bundle of packages; one package reads only resources.pri, and the sharp pictures would never be used
    $Config = [xml](Get-Content $PriConfig -Raw)
    foreach ($node in @($Config.SelectNodes("//packaging"))) { [void]$node.ParentNode.RemoveChild($node) }
    $Config.Save($PriConfig)
    Invoke-Tool $MakePri @("new", "/pr", $Layout, "/cf", $PriConfig, "/mn", (Join-Path $Layout "AppxManifest.xml"), "/of", (Join-Path $Layout "resources.pri"), "/o")

    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $OutPath) | Out-Null
    Invoke-Tool $MakeAppx @("pack", "/d", $Layout, "/p", $OutPath, "/o")
} finally {
    Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
}

$Kind = if ($TestPublisher) { "a test package ($TestPublisher)" } else { "the package of the Store" }
Write-Output "MSIX $PackageVersion, ${Kind}: $OutPath ($([math]::Round((Get-Item $OutPath).Length / 1MB, 1)) MB)"
