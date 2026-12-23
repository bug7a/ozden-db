#!/bin/bash
# Bismillah
#
# make-icons.sh - Ozden DB
# The icons of the app (src-tauri/icons/), made from src-tauri/app-icon.png (the logo of the app, 1024 px) with ImageMagick
# and cargo tauri icon. Run it again when the logo changes, then tools/make-msix-icons.sh (the Microsoft Store).
#
#     tools/make-icons.sh
#
# icon.icns (macOS) keeps the room of the logo around its square; every other file (icon.ico of Windows, the PNG files of
# Linux and of the snap) is the same picture with the square from edge to edge.
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail
cd "$(dirname "$0")/.."
command -v cargo-tauri > /dev/null || source "$HOME/.cargo/env"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# WHY: Windows and Linux draw an icon as large as its picture; with the room of the macOS icon grid (100 px of 1024 at
# each side) it was a fifth smaller than the ones beside it
SQUARE="824x824+100+100"
[ "$(magick src-tauri/app-icon.png -alpha extract -threshold 50% -format %@ info:)" = "$SQUARE" ] ||
    { echo "the square of src-tauri/app-icon.png has moved: change SQUARE in $0 and in tools/make-msix-icons.sh" >&2; exit 1; }
magick src-tauri/app-icon.png -crop "$SQUARE" +repage "PNG32:$WORK/full.png"

make_all() {
    cargo tauri icon "$1" -o "$2" > "$WORK/log.txt" 2>&1 || { cat "$WORK/log.txt" >&2; exit 1; }
}
make_all src-tauri/app-icon.png "$WORK/mac"
make_all "$WORK/full.png" "$WORK/full"
cp "$WORK/mac/icon.icns" src-tauri/icons/
cp "$WORK/full/"{icon.ico,32x32.png,128x128.png,128x128@2x.png} src-tauri/icons/

echo "The icons of the app: $(git status --short src-tauri/icons | wc -l | tr -d ' ') files differ from the last commit"
