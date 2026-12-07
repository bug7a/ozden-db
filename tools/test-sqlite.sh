#!/bin/bash
# Bismillah
#
# test-sqlite.sh - Ozden DB
# A SQLite file of the project, only for trying the app: .test-sqlite/shop.sqlite (not in git), the shop of the test
# servers (tools/sample-shop-sqlite.sql). SQLite needs no server: open the file in the app (+ > SQLite).
#
#     ./tools/test-sqlite.sh make      makes the file anew (what was changed in it is lost) and prints its path
#     ./tools/test-sqlite.sh path      prints its path
#     ./tools/test-sqlite.sh reset     deletes its folder
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

PROJECT="$(cd "$(dirname "$0")/.." && pwd)"
FOLDER="$PROJECT/.test-sqlite"

case "${1:-}" in
    # WHY cargo: the SQLite of the app makes it (core/examples/sample_sqlite.rs), no sqlite3 program is needed
    make) cd "$PROJECT" && cargo run --quiet -p ozden-db-core --example sample_sqlite ;;
    path) echo "$FOLDER/shop.sqlite" ;;
    reset) rm -rf "$FOLDER"; echo "The folder of the SQLite file is deleted." ;;
    *) sed -n '5,10p' "$0"; exit 1 ;;
esac
