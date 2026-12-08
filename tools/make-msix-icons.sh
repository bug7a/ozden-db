#!/bin/bash
# Bismillah
#
# make-msix-icons.sh - Ozden DB
# The pictures of the MSIX package of the Microsoft Store (msix/Assets/), made from src-tauri/app-icon.svg: Chrome
# draws the SVG, ImageMagick makes each size. Run it again when the icon changes (on a Mac; CHROME=<path> elsewhere).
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

CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
OUT="msix/Assets"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

"$CHROME" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
    --default-background-color=00000000 --window-size=1024,1024 \
    --screenshot="$WORK/full.png" "file://$PWD/src-tauri/app-icon.svg" 2> /dev/null

# WHY a tighter square for the small icons: the SVG keeps the room of the macOS icon grid (100 px of 1024 on each
# side); Windows draws its small icons without such room, so at 16 px the mark would be 13 px
magick "$WORK/full.png" -crop 864x864+80+80 +repage "$WORK/tight.png"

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
