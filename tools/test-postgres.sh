#!/bin/bash
# Bismillah
#
# test-postgres.sh - Ozden DB
# A PostgreSQL server of the project, only for trying the app and for its checks: its own data folder
# (.test-postgres/, not in git), port 5433, user postgres without a password, only 127.0.0.1. It never touches a
# PostgreSQL server of the computer (port 5432) or its databases.
#
#     ./tools/test-postgres.sh start     makes the data folder the first time, starts the server, loads the sample data
#     ./tools/test-postgres.sh stop
#     ./tools/test-postgres.sh status
#     ./tools/test-postgres.sh seed      loads tools/sample-shop-postgres.sql again (the database "shop" is made anew)
#     ./tools/test-postgres.sh sql       a psql prompt on the test server (the database "shop")
#     ./tools/test-postgres.sh reset     stops it and deletes its data folder
#
# The PostgreSQL 18 of Homebrew (brew install postgresql@18; it starts no server), of Debian / Ubuntu, or the pg_ctl
# on the PATH; PG_BIN=<folder> chooses another.
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

PROJECT="$(cd "$(dirname "$0")/.." && pwd)"
DATA="$PROJECT/.test-postgres/data"
LOG="$PROJECT/.test-postgres/server.log"
# WHY in /tmp: the path of a socket is at most 104 letters on macOS, and the folder of the project is longer
SOCKET_DIR="/tmp/ozden-db-test-postgres"
PORT=5433
SEED="$PROJECT/tools/sample-shop-postgres.sql"
START_WAIT=30 # seconds

find_bin() {
    if [ -n "${PG_BIN:-}" ]; then echo "$PG_BIN"; return; fi
    for folder in /opt/homebrew/opt/postgresql@18/bin /usr/local/opt/postgresql@18/bin /usr/lib/postgresql/18/bin; do
        if [ -x "$folder/pg_ctl" ]; then echo "$folder"; return; fi
    done
    dirname "$(command -v pg_ctl)"
}

BIN="$(find_bin)"

client() {
    PGOPTIONS="-c client_min_messages=warning" "$BIN/psql" -X -q -v ON_ERROR_STOP=1 -h 127.0.0.1 -p "$PORT" -U postgres "$@"
}

is_running() {
    "$BIN/pg_isready" -q -h 127.0.0.1 -p "$PORT" >/dev/null 2>&1
}

initialize() {
    [ -d "$DATA" ] && return
    mkdir -p "$DATA"
    echo "Making the data folder: $DATA"
    # WHY trust: a server of tests, reached only from 127.0.0.1 (and its socket in a folder of its own)
    "$BIN/initdb" -D "$DATA" -U postgres --auth=trust -E UTF8 --locale=C --no-instructions >/dev/null
}

start() {
    if is_running; then echo "The test server runs (port $PORT)."; return; fi
    local is_new=0
    [ -d "$DATA" ] || is_new=1
    initialize
    mkdir -p "$SOCKET_DIR"
    # WHY: pg_ctl only adds to the log, and the tests make thousands of errors on purpose: it grew to 1 GB
    rm -f "$LOG"
    # WHY on macOS: without a valid locale the server stops at its start ("postmaster became multithreaded")
    if [ "$(uname)" = "Darwin" ]; then export LC_ALL="en_US.UTF-8"; fi
    "$BIN/pg_ctl" -D "$DATA" -l "$LOG" -w -t "$START_WAIT" \
        -o "-p $PORT -h 127.0.0.1 -k $SOCKET_DIR" start >/dev/null
    if ! is_running; then echo "The test server did not start: $LOG"; exit 1; fi
    echo "The test server runs: 127.0.0.1:$PORT, user postgres, no password."
    if [ "$is_new" = 1 ]; then seed; fi
}

stop() {
    if ! is_running; then echo "The test server is not running."; return; fi
    "$BIN/pg_ctl" -D "$DATA" -m fast stop >/dev/null
    echo "The test server stopped."
}

seed() {
    client -d postgres -f "$SEED"
    echo "The sample data is loaded: $(client -d shop -At -c "SELECT count(*) FROM customers") customers."
}

case "${1:-}" in
    start) start ;;
    stop) stop ;;
    status) if is_running; then echo "runs (port $PORT)"; else echo "stopped"; fi ;;
    seed) seed ;;
    sql) client -d shop ;;
    reset) stop; rm -rf "$PROJECT/.test-postgres"; echo "The data folder is deleted." ;;
    *) sed -n '5,14p' "$0"; exit 1 ;;
esac
