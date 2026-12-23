#!/bin/bash
# Bismillah
#
# make-msix-icons.sh - Ozden DB
# The pictures of the MSIX package of the Microsoft Store (msix/Assets/), made from src-tauri/app-icon.png (the logo
# of the app, 1024 px) with ImageMagick. Run it again when the logo changes.
#
#     tools/make-msix-icons.sh
#
# The sizes: the tile (Square150x150Logo), the icon of the Start menu, the taskbar and the list of apps
# (Square44x44Logo, by scale and by target size), the logo of the package (StoreLogo); 100 % and 200 % of each. The
# names with scale-* and targetsize-* are found by resources.pri, which tools/make-msix.ps1 makes.
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail
cd "$(dirname "$0")/.."

OUT="msix/Assets"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

cp src-tauri/app-icon.png "$WORK/full.png"

# WHY only the square for the small icons: the logo keeps the room of the macOS icon grid (100 px of 1024 on each side);
# Windows draws its small icons without such room, so at 16 px the mark would be 13 px (tools/make-icons.sh does the same)
magick "$WORK/full.png" -crop 824x824+100+100 +repage "$WORK/tight.png"

rm -rf "$OUT"
mkdir -p "$OUT"
make_size() {
    magick "$WORK/$1.png" -filter Lanczos -resize "${2}x${2}" "$OUT/$3"
}

make_size full 150 Square150x150Logo.scale-100.png
make_size full 300 Square150x150Logo.scale-200.png
make_size tight 44 Square44x44Logo.scale-100.png
make_size tight 88 Square44x44Logo.scale-200.png
for size in 16 24 32 48 256; do
    make_size tight "$size" "Square44x44Logo.targetsize-$size.png"
    cp "$OUT/Square44x44Logo.targetsize-$size.png" "$OUT/Square44x44Logo.targetsize-${size}_altform-unplated.png"
done
make_size tight 50 StoreLogo.scale-100.png
make_size tight 100 StoreLogo.scale-200.png

echo "The pictures of the MSIX package: $OUT ($(ls "$OUT" | wc -l | tr -d ' ') files)"
