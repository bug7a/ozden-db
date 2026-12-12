#!/bin/bash
# Bismillah
#
# test-mysql.sh - Ozden DB
# A MySQL server of the project, only for trying the app and for its checks: its own data folder (.test-mysql/,
# not in git), port 3307, user root without a password, only 127.0.0.1. It never touches the MySQL server of the
# computer (port 3306) or its databases.
#
#     ./tools/test-mysql.sh start     makes the data folder the first time, starts the server, loads the sample data
#     ./tools/test-mysql.sh stop
#     ./tools/test-mysql.sh status
#     ./tools/test-mysql.sh seed      loads tools/sample-shop.sql again (the database "shop" is made anew)
#     ./tools/test-mysql.sh sql       a mysql prompt on the test server
#     ./tools/test-mysql.sh reset     stops it and deletes its data folder
#
# The mysqld of Homebrew (brew install mysql@8.4) or any mysqld on the PATH; MYSQL_BIN=<folder> chooses another.
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

PROJECT="$(cd "$(dirname "$0")/.." && pwd)"
DATA="$PROJECT/.test-mysql/data"
LOG="$PROJECT/.test-mysql/server.log"
PID_FILE="$PROJECT/.test-mysql/server.pid"
# WHY in /tmp: the path of a socket is at most 104 letters on macOS, and the folder of the project is longer
SOCKET="/tmp/ozden-db-test-mysql.sock"
PORT=3307
SEED="$PROJECT/tools/sample-shop.sql"
START_WAIT=30 # seconds

find_bin() {
    if [ -n "${MYSQL_BIN:-}" ]; then echo "$MYSQL_BIN"; return; fi
    for folder in /opt/homebrew/opt/mysql@8.4/bin /usr/local/opt/mysql@8.4/bin /opt/homebrew/opt/mysql/bin; do
        if [ -x "$folder/mysqld" ]; then echo "$folder"; return; fi
    done
    dirname "$(command -v mysqld)"
}

BIN="$(find_bin)"

client() {
    # WHY the character set: without it the client sends the UTF-8 of the sample as latin1 ("Ayşe" is saved as "AyÅŸe")
    "$BIN/mysql" --no-defaults --default-character-set=utf8mb4 --protocol=TCP -h 127.0.0.1 -P "$PORT" -u root "$@"
}

is_running() {
    client -e "SELECT 1" >/dev/null 2>&1
}

initialize() {
    [ -d "$DATA" ] && return
    mkdir -p "$DATA"
    echo "Making the data folder: $DATA"
    # WHY --no-defaults: the my.cnf of Homebrew (bind-address, the port of the computer's server) must not apply
    "$BIN/mysqld" --no-defaults --initialize-insecure --datadir="$DATA" --log-error="$LOG"
}

start() {
    if is_running; then echo "The test server runs (port $PORT)."; return; fi
    local is_new=0
    [ -d "$DATA" ] || is_new=1
    initialize
    "$BIN/mysqld" --no-defaults --datadir="$DATA" --port="$PORT" --bind-address=127.0.0.1 --mysqlx=OFF --skip-log-bin \
        --socket="$SOCKET" --pid-file="$PID_FILE" --log-error="$LOG" --daemonize >/dev/null
    for _ in $(seq 1 "$START_WAIT"); do
        if is_running; then break; fi
        sleep 1
    done
    if ! is_running; then echo "The test server did not start: $LOG"; exit 1; fi
    echo "The test server runs: 127.0.0.1:$PORT, user root, no password."
    if [ "$is_new" = 1 ]; then seed; fi
}

stop() {
    if ! is_running; then echo "The test server is not running."; return; fi
    "$BIN/mysqladmin" --no-defaults --protocol=TCP -h 127.0.0.1 -P "$PORT" -u root shutdown
    echo "The test server stopped."
}

seed() {
    client < "$SEED"
    echo "The sample data is loaded: $(client -N -e "SELECT COUNT(*) FROM shop.customers") customers."
}

case "${1:-}" in
    start) start ;;
    stop) stop ;;
    status) if is_running; then echo "runs (port $PORT)"; else echo "stopped"; fi ;;
    seed) seed ;;
    sql) client ;;
    reset) stop; rm -rf "$PROJECT/.test-mysql"; echo "The data folder is deleted." ;;
    *) sed -n '5,14p' "$0"; exit 1 ;;
esac
