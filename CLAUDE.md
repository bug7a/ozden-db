# Ozden DB: rules for an AI assistant

A small editor of MySQL, PostgreSQL and SQLite databases: a **Tauri 2** desktop app whose window is a page written with **basic.js** and the
**OzdenUI** components in their minimal look (plain JavaScript, no npm, no build step), and whose work is done in
**Rust**. Do not guess from React, Vue, Vite or a web framework: there is no `package.json`, no bundler, no HTML
markup to write, no CSS file. The page reaches Tauri through `window.__TAURI__` (`withGlobalTauri: true`), and only
in `ui/backend.js`.

What is done and what comes next: `plan.md` (Turkish). The commands between the page and Rust: `docs/api.md`.

## Never

- **Never connect to a MySQL server of the computer** (port 3306, its data folder, its databases): it holds the
  person's own data. Every test, check and try uses **the test server of the project**, `./tools/test-mysql.sh`
  (port 3307, its data in `.test-mysql/`, user root without a password, only 127.0.0.1); on Windows its twin
  `tools\test-mysql.ps1` (the ZIP of MySQL 8.4, `MYSQL_BIN`). Nothing that changes data runs anywhere else.
- **Never connect to a PostgreSQL server of the computer** (port 5432, its data folder, its databases): the same rule.
  The test server of the project is `./tools/test-postgres.sh` (port 5433, its data in `.test-postgres/`, user
  postgres without a password, only 127.0.0.1; PostgreSQL 18 of Homebrew or `PG_BIN`); on Windows its twin
  `tools\test-postgres.ps1` (the ZIP of PostgreSQL 18 of EnterpriseDB, `PG_BIN`). Its tests read the database
  `shop` and write only in schemas of their own in the database `ozden_test`.
- **Never a password in a file**, a log or a test: it goes to the store of the system (`keyring` in `settings.rs`),
  the SSH secret too (`<id>:ssh`). The window check keeps none (it gives the page the secrets of its test servers in
  memory). The query history and the open tabs never write a text that may hold a password (`history.rs`,
  `tabs.rs`).
- **Never trust an SSH server without its key**: the key is checked against `~/.ssh/known_hosts` (only read, never
  written) and `known_hosts` of the folder of the settings; an unknown one is asked to the person
  (`SSH_UNKNOWN_HOST_KEY`), a changed one is refused. No check, test or setting skips it.
- **Never `cargo tauri dev` as a check**: it opens the app and waits for a person to close it. The window check does
  the same work and ends by itself. Say in a line before a check opens a window.
- **Never loosen the security policy** (`csp` of `tauri.conf.json`, `capabilities/default.json`) to make an error go
  away: find the one permission it needs. The page has `core:default`, `dialog:allow-save` (an export),
  `dialog:allow-open` (an SSH key file), `core:window:allow-destroy` (the window closes after the page asked about
  its changes) and `opener:allow-open-url` only for the addresses of About (the sites of the author and of Tauri,
  the page of Claude Code); the dialogs, the window and the links are called only in `ui/backend.js`.

## The files

```text
ui/index.html            the page: the scripts in order (basic.js, components.min.js, backend.js, sample.js, app.js, ...)
ui/backend.js            the ONLY file that calls Rust (Backend.call); in a browser it gets the answers of sample.js
ui/sample.js             the sample answers (a copy of tools/sample-shop.sql in small): the page without Rust
ui/app.js                the window: the tool bar, the tree, the tabs, the status bar, the shortcut keys (start()); the list
                         of the connections, and a connection that did not open (App.notOpened: it stays selected with
                         its error, the open one stays open)
ui/cell-values.js        what a column takes: a text written into a cell checked by the type of its column
                         (whole numbers and their range, decimals, dates, times, the length of a varchar)
ui/table-tab.js          the rows of a table: pages, WHERE (its buttons stand in the field), sorting, editing a cell (a key
                         is chosen from the rows it may point at), new and deleted rows, Save
                         (asked first when ON DELETE CASCADE... changes other tables), Rows / Structure (its foreign
                         keys), a link to the rows of a foreign key (the menu of a cell), Import, Export, Open as
                         SQL (the SELECT of the page, written by Rust: page_sql), Show SQL (what Save runs: save_sql)
ui/table-undo.js         the steps of the changes not saved (⌘Z, ⇧⌘Z, the button of the footer): a new act that changes rows
                         runs in TableUndo.asStep() and calls rememberRow() before it changes one
ui/filter-dialog.js      THE WINDOW OF THE CONDITIONS (the first button of the WHERE field, two lines of the menu of a
                         cell): the WHERE with rows in place of SQL; Rust writes the text and reads it back (filter.rs)
ui/filter-values.js      its list of the values of a column with check boxes (a foreign key: the key and the name)
ui/query-tab.js          the SQL tab: CodeEditor (the names of the database, JOIN ... ON from its foreign keys), Run /
                         Stop, the results (a cell opens in the value window), Export, the history of a run
ui/connection-dialog.js  the dialog of a connection (its SSH server too) and the question of its secrets
ui/import-dialog.js      a CSV file into a table: the first rows, the delimiter, the column of each value
ui/value-dialog.js       the whole value of a cell in a window: read (a view, a result) or written (a JSON value,
                         indented letter by letter: no JSON.parse, so no number is rounded); Show SQL uses it too
ui/settings-dialog.js    Settings (the button of the tool bar, ⌘,): the theme (taken at the next start: a question offers to
                         start again now, restart_app) and the size of the text (the zoom of the webview, at once;
                         ⌘+ / ⌘− / ⌘0 too); Rust keeps them (preferences.rs)
ui/about-dialog.js       About (the ⓘ of the tool bar): the version, what the app is made with, the author and
                         Claude Code; a row opens its address in the browser (Backend.openLink, opener: only the
                         allowed addresses), a long text slides under the mouse (ScrollingText); Licenses shows
                         THIRD-PARTY-NOTICES.txt of the package in the value window (notices.rs, no network)
ui/images/logo.png       the logo (its source: src-tauri/app-icon.png, 1024 px, the only source of every icon: the icons of
                         the app in src-tauri/icons/ by tools/make-icons.sh, msix/Assets/ by tools/make-msix-icons.sh;
                         only icon.icns keeps the room around the square, as macOS wants it: Windows and Linux draw the
                         picture as large as it is; the paper boat of basic.js is never an icon of Ozden DB)
ui/schema-dialog.js      the changes of the structure: a column, an index, a new table, a new name, a drop; each
                         dialog shows the statement Rust wrote (schema_sql) before it runs; a type is a free field
                         with the list of the common types of the kind beside it
ui/database-dialog.js    a new database and the drop of one (PostgreSQL: a schema): what goes with it, its name written by
                         hand; it stands on the dialog of schema-dialog.js
ui/database-export.js    a whole database into a file (structure, rows, both; SQLite: a copy of the file), of chosen tables;
                         what was written, and what is not in the file, at the end
ui/database-import.js    a file of it read back: into a new database (SQLite: a new file), or only its rows into tables that are
                         there; nothing that is there is written over
ui/work-dialog.js        the window of a work that may take minutes: what is done now, for how long, Stop; the window of the
                         app asks before it closes under one (WorkDialog.confirmClose)
ui/basic/, ui/comp/      the library and the components (minified copies: never edit them)
ui/comp/API.md           the params, functions and style packages of each component of the copy
core/src/lib.rs          ozden-db-core: the shapes of the data and the Driver trait (no Tauri in it)
core/src/read_only.rs    THE LOCK OF A READ-ONLY CONNECTION: ReadOnlyDriver before the driver (a new function of Driver
                         that writes is refused in it), the list of the statements a run may have; the sessions are
                         locked in the drivers
core/src/mysql.rs        the MySQL driver (mysql_async, text protocol: every value is the text the server wrote)
core/src/mysql_schema.rs the statements of a change of the structure (a type read word by word) and the definition
                         of a column read back (a column it can not write again exactly is locked)
core/src/sql.rs          the check of a WHERE condition (one expression, no ";") and of the statement of an export
core/src/export.rs       the rows into a CSV file or SQL INSERT statements, one row at a time
core/src/dump.rs         A DATABASE AS A FILE: its form (each statement under a line of its own, the sum at the end), written and
                         read; the progress and the Stop of a long work; mysql_dump.rs, pg_dump.rs, sqlite_dump.rs: what of
                         each kind goes into it and in which order. A thing left out is always said (notes)
core/src/restore.rs      THE FILE READ BACK: read whole and checked before a statement runs (a new part of a file gets its line in
                         the RULES of its kind), the columns of only the rows compared; mysql_restore.rs, pg_restore.rs,
                         sqlite_restore.rs: an error or a Stop leaves nothing, each kind its own way
core/src/name_sql.rs     a name as a query must write it (in quotes only when it needs them), for the list of the SQL editor; its test takes every
                         keyword of the server as a name (core/tests/common/offered.rs)
core/src/new_file.rs     a file of the app is written under a name no other file has, and no SQLite file beside an old log
core/src/mysql_kept.rs   what MySQL does not give as it is for a file: the exact default of a FLOAT, the rows that will differ counted
core/src/import.rs       a CSV file read row by row (RFC 4180, UTF-8), its preview; a file changed after its preview is refused (its
                         size and its time, compared again at every read: SteadyFile)
core/src/doubt.rs        A SAVE WITHOUT AN ANSWER (its COMMIT was sent, the network went): the server is asked whether it is written
                         before anything is saved again; a new way of committing the person's data ends in it
core/src/written.rs      THE ONE GATE OF A WRITTEN VALUE: what each type of the three kinds keeps of a text as it is, else an
                         error (a Save, a row of a CSV file, a default); a new type gets its Rule and its row in CASES
core/src/mysql_exact.rs  a result with a FLOAT read in the binary protocol (the text one gives 6 digits)
core/src/mysql_type.rs   a new type of a column tried on its values before the change (ALTER TABLE can not be taken back): the
                         same ALTER on a temporary copy, there and back
core/src/mysql_witness.rs  the rows that tell whether a Save without an answer was written: as they were before the Save, as they
                         are before its COMMIT, as they are now (some of each kind: another session may have deleted one); "not written"
                         is said only when none of its other new rows is there and every one has a known key
core/src/mysql_moments.rs  the TIMESTAMPs of an SQL file in UTC, value by value (the session keeps its zone: its condition too); a
                         moment a query can not tell (the hour that comes twice) is refused
core/src/uses.rs         what names a column or a table in a text of its own (a view or a trigger of MySQL, the function of a
                         trigger of PostgreSQL; of another table and another database too), read word by word: a change that
                         takes the name away is refused, also the drop of a table; SQLite: a write into every table tried before and after
core/src/trigger_text.rs  the statements of a trigger read for it: the tables with their other names, the columns, whole rows
                         (SELECT *, NEW.*, VALUES without columns); a new way a trigger may name a thing gets its case in its tests
core/src/mysql_import.rs its rows into a table: INSERTs of 500 rows in one transaction, a strict sql_mode (fewer rows
                         when they are long: a statement stays under max_allowed_packet)
core/src/mysql_sql.rs    the statements of a run, one by one as the mysql client sends them (DELIMITER, the body of a routine)
core/src/databases.rs    a new database and the drop of one, what is in it counted; mysql_databases.rs and pg_databases.rs: what may
                         not be dropped (a DROP ... CASCADE is taken back when it took something of another schema)
core/src/json_text.rs    a JSON as it is written: a key twice in one object (JSON of MySQL and jsonb lose a value)
core/src/mysql_links.rs  the foreign keys of a table (both sides) and the condition of a linked row (row_filter)
core/src/mysql_sessions.rs  the session of an SQL tab: its own connection, kept from one run to the next
core/src/sqlite.rs       the SQLite driver (rusqlite, SQLite bundled in the app): the file, the tree, the pages, the
                         runs, the sessions, Stop (interrupt), export
core/src/sqlite_names.rs a name in double quotes that is no column is an error, not a text (a statement or a condition of the
                         person, a dropped column a view uses); the texts of an old view or trigger still work, and the
                         names of the statement that reads it stay names
core/src/sqlite_plan.rs  the every-row ask of a run: does its plan find the table it changes by a key
core/src/sqlite_reach.rs  which rows the list of a foreign key may offer: SQLite says it, in a database in the memory
core/src/sqlite_save.rs  a Save (BEGIN IMMEDIATE, each statement exactly one row, the old-value check) and an import
core/src/sqlite_schema.rs  the structure, the indexes, the foreign keys, row_filter and the changes of the structure
core/src/postgres.rs     the PostgreSQL driver (tokio-postgres, TLS with rustls): one database a connection, its
                         schemas in the tree, the pages (every value cast to text), the runs (the simple query; the
                         every-row ask from EXPLAIN), the sessions, Stop (the cancel key), export (a cursor)
core/src/pg_save.rs      a Save (one transaction, a wait of 10 s at most for a held row, exactly one row a
                         statement, the old text compared) and an import; a value sent as a text parameter
core/src/pg_schema.rs    the structure from the catalog, the foreign keys, row_filter and the changes of the structure
                         (one transaction; a new type checked against the values first)
core/src/pg_sql.rs       the SQL text as PostgreSQL reads it: statements split, the condition kept to one
core/src/grid.rs         what the drivers share for the grid: the WHERE and ORDER BY of a page, the texts of a Save
core/src/conditions.rs   the conditions of a WHERE joined with AND: one is not added twice; a text that is not plainly such a
                         list stays one condition
core/src/filter.rs       the conditions of the window of the WHERE as the text after WHERE, and that text read back into
                         them: a row is tried and written again, and kept when it gives the same words; the SQL of each
                         kind is in its Dialect (mysql_links.rs, pg_schema.rs, sqlite_schema.rs)
core/src/tunnel.rs       the SSH tunnel (russh): the key of the server, the login (a password, a key file or the
                         SSH agent), a port of 127.0.0.1
core/src/ssh_test_server.rs  an SSH server and an SSH agent (Unix) for the tests and the window check only (feature
                         test-ssh-server)
src-tauri/src/           main.rs (the commands in generate_handler!), connections.rs (the open connections and
                         their commands, export), settings.rs (connections.json, the passwords, known_hosts,
                         the lock of the files of the settings), history.rs (history.json), tabs.rs (tabs.json:
                         the open tabs of each connection),
                         menu.rs (macOS: the menu of the app, its Quit asks the page first), preferences.rs
                         (preferences.json: the choices of Settings; it makes the window, so its page gets them
                         before its scripts, and it has the ground of a dark theme before the page is drawn),
                         notices.rs (THIRD-PARTY-NOTICES.txt of the resources, for About),
                         whole_database.rs (a database into a file and back, a SQLite file copied: works with a progress
                         and a Stop), check.rs (the window check)
src-tauri/tests/project.rs   the page and the app together: every command the page calls exists, and is called
core/tests/mysql.rs      the driver on the test server (common/: what the test files share; common/conditions.rs: the
                         conditions of the window of the WHERE, on every kind: also each condition a person may write by hand, opened and
                         applied with nothing changed)
core/tests/schema.rs     the changes of the structure; a column written again changes nothing
core/tests/databases.rs  a new database and the drop of one, in databases of their own (ozden_safety_...)
core/tests/dump/         a database written into a file, run into a new one and written again: the same file (three kinds);
                         the chosen tables, the notes, one moment, Stop (OZDEN_DB_KEEP_DUMPS=<folder> keeps the files);
                         restore.rs: the file read back by the app, the files and the rows it refuses; samples.rs: the
                         databases (a new sort of thing in a file gets its line there); losses.rs: what a file once lost
core/tests/import.rs     a table exported and imported again is the same; a bad row writes nothing
core/tests/links.rs      the foreign keys of the sample tables; a link finds exactly its row (a quote, a backslash...)
core/tests/strict.rs     a server set otherwise (no strict sql_mode, NO_BACKSLASH_ESCAPES): the data is kept
core/tests/packet.rs     a server with a small max_allowed_packet: an import of long rows is written whole
core/tests/sessions.rs   the session of an SQL tab: a transaction over two runs, Commit, Roll back, a closed tab, a
                         lost session, a Stop (common/cable.rs: a network the test cuts and mends, also right before or
                         after a COMMIT)
core/tests/saves.rs      a Save that meets another session or a cut network: nothing twice, nothing lost without a word (a new
                         way a lost answer may be told wrong gets its case there); a script that is stopped writes no more
core/tests/stops.rs      what is stopped sends no more when it is not alone: the scripts of a closing connection (none
                         goes on to its next statement), a KILL while the pool is full or behind a slow login, a Stop
                         that comes with a closed tab, a SQLite file held by another program when a tab opens it or
                         reads a plan
core/tests/random_stops/ A RANDOM STOP of each kind: a script nobody chose is ended at a random moment (Stop, a closed
                         tab, a closed connection, the end of the app), sometimes while a second tab waits for a row it
                         holds; the table read past the app (outside.rs) must be what the answers said. acts.rs: a new
                         sort of statement gets its line there; wire.rs: each new connection is late, so the cancels land
                         in any order
core/examples/bridge.rs  the page without its window: ui/ and the commands over HTTP, for checks/random-user/
core/tests/sqlite.rs     the SQLite driver on a file of its own (no server): values, Save, rowid, conflicts, every
                         row, sessions, Stop, structure, export and import
core/tests/postgres.rs   the PostgreSQL driver on its test server: the tree of schemas, values and their order,
                         Save and conflicts, every row, sessions, Stop, structure and its changes, export, import
core/tests/round_trip/   every type, through every way a value is written, on the three kinds: it arrives as it is or is
                         refused with an error (types.rs: the types and their values, judge.rs: what is the same, bench.rs:
                         the tables read past the app); OZDEN_DB_MATRIX=<words>: only the types with one of them
core/tests/random_database/  A RANDOM DATABASE of each kind (a seed): into a file and back, a cell saved, a column, an index or a
                         table changed: nothing else may change, and what could be written before can be written after (alive.rs).
                         mysql.rs, postgres.rs, sqlite.rs: what it is made of (a new type or a new thing of a table gets its line
                         there), triggers.rs: the triggers that name columns, seen.rs: the database read past the app
core/tests/trigger_judge.rs  THE SERVER AS THE JUDGE of a refused change: every trigger of its list meets every change of the structure;
                         a change that is made must not stop the trigger, one that is refused must (made past the app then). A new
                         way of writing a trigger gets its line in BODIES; OZDEN_DB_JUDGE=<words>: only the ones with them
checks/random-triggers.py  triggers nobody wrote by hand, for the judge (OZDEN_DB_JUDGE_FILE): after a change of trigger_text.rs
core/tests/random_session/  A RANDOM SQL TAB of each kind: scripts nobody chose run in the session of a tab and, one statement at a
                         time, through the library of the server (twin.rs): the same results, the same rows seen from outside, and
                         the tab knows when a transaction is open. script.rs: a new sort of statement gets its line there
core/tests/read_only.rs  nothing writes through a read-only connection (MySQL; the same in sqlite.rs and postgres.rs,
                         what every kind must do in common/locked.rs: a new way of writing gets its line there)
core/tests/conflicts.rs  two sessions, one cell: a cell changed by another is not written over, and a cell saved with
                         the value read never meets a conflict (a float, a collation, a zero date...)
checks/window-check.js   the page played in its real window
checks/random-user/      THE RANDOM USER: a person without a plan plays the grid with real keys and a real mouse (edit, paste, undo,
                         Save, tabs, another session, a network that fails), and after every act the model (model.js), the
                         screen and the table must be one; acts.js: the acts, user.js: the hands and eyes, run.js: the start
tools/test-mysql.sh      the test server (test-mysql.ps1 on Windows); tools/sample-shop.sql its data
tools/test-postgres.sh   the test server of PostgreSQL (test-postgres.ps1 on Windows); tools/sample-shop-postgres.sql its data
msix/                    the MSIX package of the Microsoft Store (Store ID 9PLJ5MVM6JXT): AppxManifest.xml with the
                         identity of Partner Center, Assets/ (made by tools/make-msix-icons.sh from app-icon.png);
                         tools/make-msix.ps1 packs it (Windows SDK), .github/workflows/msix.yml makes it from a release
PRIVACY.md               the privacy policy (the Store links to it): what the app keeps and where it connects
THIRD-PARTY-NOTICES.txt  the licenses of the crates and parts in the app, made by tools/make-notices.py (run it again
                         when Cargo.lock changes); with LICENSE and NOTICE a resource of every package
                         (bundle.resources of tauri.conf.json) and of the MSIX; About > Licenses shows it
tools/test-sqlite.sh     a SQLite file to try the app by hand (.test-sqlite/shop.sqlite; test-sqlite.ps1 on Windows), the
                         shop of tools/sample-shop-sqlite.sql made by core/examples/sample_sqlite.rs (the SQLite of the app)
tools/sample-database.sql  the sample database of the app (Try a sample; built in by core/src/sqlite.rs) and of a
                         release (build.yml, core/examples/sample_database.rs): what a user sees first, so no test
                         tables in it (they are in sample-shop-sqlite.sql)
snap/                    the snap of the Snap Store: snapcraft.yaml (built from the code, amd64 and arm64), local/ its
                         desktop file; .github/workflows/snap.yml builds and tries it with tools/snap-check.sh
```

## Running and checking

```sh
./tools/test-mysql.sh start                       # once: the test server (MySQL 8.4 of Homebrew), port 3307
./tools/test-postgres.sh start                    # once: the test server of PostgreSQL 18, port 5433
./tools/test-sqlite.sh make                       # a SQLite file to try the app: .test-sqlite/shop.sqlite, made anew
cargo fmt --all --check                           # the code is formatted (cargo fmt --all writes it)
cargo clippy --workspace --all-targets --features ozden-db/window-check -- -D warnings
cargo test --workspace                            # the core, the driver on the test server, the project tests
cd src-tauri && cargo run --features window-check # the page in its real window (15 s; stopped at 2 min)
```

- The window check prints a line for every step and ends with `WINDOW CHECK: ALL PASS` (exit code 0). It keeps its
  connections in a folder of its own (`OZDEN_DB_CONFIG_DIR`), so the person's list is not touched. A new feature gets
  a step in `checks/window-check.js`: `await WindowCheck.until(() => ..., "what it waits for")`, then
  `WindowCheck.expect(isTrue, "what it saw")`. A step must not open a dialog of the system (it would wait for a person).
- **A window with a text written in it** (a Dialog with fields) asks before Escape or a click beside it closes it:
  `askBeforeFieldsAreLost(dialog)` right after it is made (`app.js`), `askBeforeTextIsLost` for a text of its own. While
  a window is open the shortcut keys of the app do nothing (`onShortcutKey`): a new key goes under that line.
- **The random user** (`checks/random-user/`, no window: a Chrome of its own, the two test servers, a SQLite file of its
  own) is run after a change of the grid, of Save or of a load: `cargo build -p ozden-db-core --example bridge`, then
  `node checks/random-user/run.js --seeds 1-20 --steps 150` (about 5 min). A failure names its seed, which plays the same
  acts again (`--kind mysql --seeds 37 --steps 240 --verbose`). First ask which of the two is wrong, the page or the model;
  a new way of changing a cell gets its act in `acts.js`.
- **The random databases** and **the random SQL tabs** run with `cargo test` (a few seeds a kind, a few seconds); after a change
  of an export, an import, a Save or the structure (of a run or a session: `--test random_session`) run more:
  `OZDEN_DB_SEEDS=1-200 OZDEN_DB_KINDS=sqlite,mysql cargo test -p ozden-db-core --test random_database -- --nocapture`
  (PostgreSQL: 2 s a seed); `OZDEN_DB_SHOW=1` prints every statement. `servers.yml` plays 60 seeds on the older servers: what
  only they do (MariaDB, PostgreSQL 14) is seen nowhere else.
- **The random stops** run with `cargo test` (6 seeds a kind, 3 s); after a change of a Stop, a cancel, a session or a
  close (`Running` of grid.rs, `cancel_query` / `close_session` / `close` of a driver, `mysql_sessions.rs`) run more:
  `OZDEN_DB_SEEDS=1-300 cargo test -p ozden-db-core --test random_stops -- --nocapture` (about 2 min). A race shows in a few
  of many seeds: a red seed is played again a few times (`OZDEN_DB_SEEDS=17 OZDEN_DB_KINDS=mysql OZDEN_DB_SHOW=1`). What is
  known and not fixed yet is counted, not failed (`KNOWN_STOP_ERRORS`, `SILENT_TAKE_BACK` in its main.rs; both empty now):
  a fix takes its line out.
- The look: the page in a browser with the sample answers. From the root of js-components (Live Server, port 5505):
  `node test/screenshot.js __projects/ozden-db/ui/index.html` (`?dark` / `?light` force the theme, `?empty` no
  connection; `--run` code is the body of an async function: `await` at the top level, no IIFE).
- The website is made outside this repository (js-components: `__projects/webpage-ozden-db/`, its `readme.md`). Its
  live demo is this window (`ui/index.html?dark`, the sample answers: three connections, MySQL, PostgreSQL and a SQLite
  file, with the same tables; the first is opened at the start), and it opens a table with `App.tree.expand`,
  `databaseKey`, `openTableTab` and `App.open`: a new name of one of them changes `DEMO.firstSteps` there too.
- The SSH tunnel needs no SSH server of the computer: the tests of `tunnel.rs` and the window check start their own
  (`ssh_test_server.rs`, a free port of 127.0.0.1, one user, forwarding only to 127.0.0.1). The SSH agent too
  (`TestSshAgent`, macOS and Linux: a socket in their folder; the window check points SSH_AUTH_SOCK of the app to it):
  **never the agent of the person** (its keys are theirs). On Windows the agent is checked by hand.
- SQLite needs no server: `core/tests/sqlite.rs` makes its files in the folder of the system for temporary files
  (`ozden-db-test-...`, the ones of an earlier run deleted), the window check one in its own folder
  (`CHECK.sqliteFile`). **Never a SQLite file of the person** (an app's database, a file in their folders). To try
  the app by hand: `./tools/test-sqlite.sh make` (the shop of the test servers in a file of the project; it deletes
  only that file).
- **On Windows** (winpc of the author: `%USERPROFILE%\claude\ozden-db`, MySQL in `%USERPROFILE%\claude\mysql-8.4.11`,
  PostgreSQL in `%USERPROFILE%\claude\postgresql-18.7\pgsql`; the folder is a shallow clone of GitHub, brought to the
  pushed main with `git fetch --depth 1 origin main; git reset --hard FETCH_HEAD`, not a copy sent from the Mac):
  `powershell -ExecutionPolicy Bypass -File tools\test-mysql.ps1 start` (`MYSQL_BIN` = the bin folder of the MySQL
  ZIP), the same with `tools\test-postgres.ps1` (`PG_BIN`), `cargo test --workspace`, and the window check built with `cargo build --features window-check` in
  `src-tauri`. Over SSH a program has no desktop: the window check runs in the session of the user through
  `_ai-tools/winpc-window.sh` of js-components (`--exe ...\target\debug\ozden-db.exe --exit-wait 120`).
- `OZDEN_DB_TEST_MYSQL=host:port` and `OZDEN_DB_TEST_POSTGRES=host:port` point the tests and the window check at
  another server with the same sample data (the Linux job of `tests.yml`). The Windows job of `tests.yml` starts the
  PostgreSQL of the runner (an older version than 18) with `tools\test-postgres.ps1`: the tests of PostgreSQL run
  there too, not the ones of MySQL.
- `servers.yml` runs the tests of the core and the window check against MySQL 8.0, MariaDB 10.11 / 11.4 and
  PostgreSQL 14 / 16 / 17 (containers of GitHub, `tools/sample-shop.sql` loads into MariaDB too): the website and the
  README name only the servers that pass there. MariaDB differs: its JSON is a `LONGTEXT` with `CHECK (json_valid())`
  (`read_mariadb_check`: read as json, another CHECK of a column locks it), it gives a default quoted (a backslash in
  it locks the column) and NULL as the text `NULL`, it keeps a JSON as written (MySQL in one line of its own).

## The rules of the code

- **A command**: the function in `src-tauri/src/` (`#[tauri::command]`, `async` when it waits for a server), its
  line in `generate_handler!` of `main.rs`, one function in `ui/backend.js`, its answer in `ui/sample.js`, its line in
  `docs/api.md`. The arguments are camelCase from the page (`keep_password` is `keepPassword`); an `Err` is a text for
  the person. `cargo test` names a command missing on one side.
- **The core knows no Tauri** and no window: a web version calls the same functions. The SQL of a kind (quoting the
  names, the pages, the types) stays in its driver; the page never builds SQL, it sends the text the person wrote.
- **A value of a cell is a text** (or null, or `{ binary, hex }`): never parse a number of the server into a
  JavaScript number.
- **One app at a time** (`tauri-plugin-single-instance`): a second start gives its files to the open app and ends.
  The window check does not add the plugin: an installed Ozden DB of the same identifier would take its start. The
  snap does not either (`is_in_snap` of `main.rs`): it would need a dbus slot, which the store gives only after a
  review by people; there a second start opens its own window. So a file of the settings may have two writers:
  `connections.json`, `history.json`, `tabs.json` and `preferences.json` are read again at every change under a lock
  between the apps (`lock_file` of `settings.rs`: `<file>.lock` beside the file, taken before the read and held until
  the new file has taken its place); a new file of the settings that is read, changed and written takes it too. One
  connection open in two windows: `save_tabs` writes the tabs of its window, then the ones the other window wrote since
  (`SEEN_TABS` of `tabs.rs`); a tab is known by its id (made by the page at its first write, kept in `tabs.json`; `""` in
  a file of v0.4.5) and its content, so a draft of either window comes back, also a copy of the same text; the close of a
  window or of a connection writes its tabs also with no change (a tab the other window closed stays).
- **The bytes of a file chosen for a cell stay in Rust** (`src-tauri/src/cell_files.rs`): the page gets a token, the
  size and the first bytes. A Save compares an old value of bytes by its size and first bytes, as every other cell.
- **Text from the server or from the person goes in with `plainText`**, never `text` (that is HTML): the names of
  tables and columns too. The window check opens a table named ``odd `name`` with a column `<b>html</b>` to prove it.
  The one exception: a statement shown in the colors of SQL goes in as the HTML of `CodeEditor.colorHtml`, which
  escapes every part (`schema-dialog.js`).
- **The data of the person comes first**: a Save is one transaction in a strict `sql_mode`, each row found by its
  primary key and exactly one row changed (`client_found_rows`), each changed cell compared with the value the grid
  read (`RowChange.old`: another session's change is not written over); the SQL tab runs with `sql_safe_updates` (the page
  asks before a statement of every row) in a session of its own: a transaction stays open there only while the
  page shows it, and is asked about before the tab, the connection or the window closes; whatever ends a session
  takes it back, never commits it, and a lost one is said (`mysql_sessions.rs`); what is stopped (Stop, a closed tab, a closed
  connection, the end of the app: `OpenConnections.close_all`) sends no more, also between two statements of a script
  (every running query of a closing connection is marked before the first cancel, `Running::stop_all`, so no script
  sends its next statement; then all are cancelled at once, best effort: a MySQL KILL on a login of its own outside the
  pool, its answer waited for `KILL_ANSWER_LIMIT` at most, by a close and by a Stop (a KILL with no answer in
  that time is not sent again: a late one would stop the next statement of the tab, MySQL kills what runs now), one that finds the connection gone is a done Stop; the stop
  is read again right before every statement the driver sends (the first, a prepared one, its own COMMIT); a statement the server has already started may still finish,
  a limit (plan.md) the questions of the page say; no order of the cancels and no resending (plan.md says why); a SQLite run is watched before its file is opened and reads the stop again right before each statement,
  and a stopped write that took its transaction back says so, `TAKEN_BACK_TEXT`); a table that can
  not take changes back (MyISAM) is asked about. SQLite keeps the same rules its own way (`sqlite_save.rs`: `BEGIN
  IMMEDIATE`, exactly one row a statement, the old value compared as a value and as a text, a value bound by the type of its
  column (`column_value`: a text column keeps `1e20` letter by letter); the every-row ask from
  `EXPLAIN QUERY PLAN`; a table with no primary key by its `rowid`; a missing file is an error, never made), and
  PostgreSQL its own (`pg_save.rs`: one transaction with a `lock_timeout`, exactly one row a statement, the old value
  compared as a text; the every-row ask from the plan of `EXPLAIN`; a table with no primary key is only read; a new
  type of a column checked against its values first, `pg_schema.rs`). **A value arrives as it is or is refused with an
  error, never a third thing**: every written text goes through `written.rs`, and a new type, or a new way of writing (an
  import, a change of the structure), gets its line in `core/tests/round_trip/` (a path that may refuse a value of its
  own type says why in `MAY_BE_REFUSED`). Nothing may loosen these, and a new way of writing gets its test in
  `core/tests/` too (`strict.rs` for a server that is not strict). A change of the structure (`mysql_schema.rs`) writes what Rust read, never the text of the person as it
  is, and a column it can not write again exactly is locked, not guessed; a new type is tried on the values first
  (`mysql_type.rs`, `TypeGuard` of `pg_schema.rs`).
- **An answer that comes late is dropped**: a load or a run carries a number (`loadNumber`, `runNumber`) and a handle
  (`isOpenHandle`); an answer of an older one changes nothing.
- **Unsaved changes are asked about** before anything that would lose them (another page, a sort, a filter, closing a
  tab, another connection): `confirmDiscard()`.
- The page follows the rules of js-components (`CLAUDE.md` and `context/basic-js-code-rules.md` there): named
  constants at the top, short functions, `// WHY:` comments only, the house header (`Bismillah` on the first line, the
  license block at the end). Read its part of `ui/comp/API.md` before the first use of a component (the examples
  and the details: the header of its source in js-components); never invent a param.

## The components

`ui/comp/components.min.js` holds the components listed in `ui/comp/_sources.txt`, made from `comp/` of js-components;
`ui/comp/API.md`, made with it, lists their params, functions and style packages.
To add one or to take a newer copy, change that list and run, from the root of js-components:

```sh
./_make-standalone.sh __projects/ozden-db/ui --in-place
```

The window uses the `minimal` / `minimalDark` packages (`STYLE_NAME` in `app.js`), chosen once at the start from the
look of the system or from Settings. The colored themes (Night blue, Warm brown, Forest green, Deep teal: `COLORED_THEMES`)
are packages of MinimalAccent made at the start: `MinimalAccent.addPackages(name, { dark: { accent, ground, focus, code } })`
puts every component on their ground with the accent of the theme (`danger` there would change the red too); the colors
of meaning (`MEANING_COLORS`, `getMeaningColor`) are the app's own. **A color says one thing:** a theme moves what is
near its accent (`meaning`, `code`, `colors` of its entry). Their draft: `_designs/ozden-db.htm` of js-components. A new
component needs nothing for them (it is in `MinimalAccent.COMPONENTS` of the kit); a new color of the page reads on
their grounds (4.5:1), and the red of an error on the fill of a new row too ("required" stands there). A new theme: its
entry, `THEME_NAMES`, `THEMES` (settings-dialog.js), `Theme` (preferences.rs: its title bar and its ground, which a test
compares with the page's).

**No animation without end** in the page (a spinner, a busy ring, dots): WebKit then draws a frame after the other, and
in each the main thread waits a few milliseconds. Where the timers of macOS come late (a VM, a runner of CI: 30 ms in
place of 8), the waits are longer than a frame and queue up: the events of Tauri and the answers of the async commands
stand behind them. Something that waits shows a text that changes once a second ("Reading the rows… 3 s",
`TABLE_LOAD_COUNT_STEP`); `StatusBar.setBusy()` is not used. The window check fails when one runs while a page is read. A
blinking caret does the same (WebKit, every text field), so the macOS job of `tests.yml` turns the late timers off
(`kern.timer.coalescing_enabled=0`) and runs the window check once: a failure there is a real one.

## Reading the files of the project

The headers of some files (`ui/basic/*.min.*`, the `.rs` and `.yml` files) hold the e-mail address of the author. A
tool of this computer refuses a command that prints it: read those files with `grep -v "@" <file>`, and change them
with an edit of the lines you need, not by printing the whole file.

## Git

This folder is a git repository of its own (it lives in the gitignored `__projects/` of js-components). Small
commits on `main`, no Claude credit line. Its repository is public, `github.com/bug7a/ozden-db`: a finished commit is
pushed, and `tests.yml` (Linux with the window check, macOS, Windows) and `servers.yml` (the older servers) run on
every push to `main`: watch both (`gh run list --commit <sha>`), a test of a new feature of a server may fail only
on the older one; a tag `v*` starts
`build.yml`, which makes a draft release: a tag only when the person asks, and when the release bar of `plan.md` holds
(2026-12-15: a narrow round of an independent Claude agent that did not write the fixes, `checks/codex-round.md`, finds no P0 outside the known limits of `plan.md`, the random tests pass many seeds, both jobs of CI are green). Before the person publishes it,
`gh workflow run try-deb.yml -f from=vX.Y.Z` (or the number of a run of `build.yml`) installs its `.deb` on a clean Ubuntu 24.04 and 22.04 (x86_64: the Linux
machine of the Mac is arm64) and starts it on a virtual screen: it must still run after 15 s.

**The Microsoft Store** (Partner Center of the author, the product "Ozden DB", an MSIX app): after a release is
published, `gh workflow run msix.yml -f from=vX.Y.Z` installs its setup on a clean Windows, packs the same
`ozden-db.exe` into the MSIX of the Store (the artifact `msix-store`; the Store signs it) and tries a copy signed by a
test certificate of the runner: installed, started, the App Certification Kit (its optional "Blocked executables"
fails: Rust and the opener can start a process, so no Windows in S mode). The person uploads the package and presses
Submit in Partner Center; a new version of the package is a new submission there. When `PRIVACY.md` changes, the
Store's privacy policy points at it already (its address on GitHub).

**The Snap Store** (the App Center of Ubuntu; the snap `ozden-db`): `snap/snapcraft.yaml` builds the app from the code
(amd64 and arm64, against the WebKitGTK of Ubuntu; at run time GTK and WebKitGTK come from the GNOME runtime of the
store: the snap is about 5 MB). `gh workflow run snap.yml --ref vX.Y.Z` builds both, installs each on a clean Ubuntu
24.04 with its permissions (`tools/snap-check.sh`), starts it (still running after 20 s; a second start with a file
runs as its own app) and runs the window check inside the snap (amd64); the snaps are its artifacts.
The person uploads them (`snapcraft upload --release=stable`). password-manager-service, ssh-keys and
removable-media are connected by the person until the store connects them by itself. Not Flathub: its rules refuse
an app and a manifest made with AI (plan.md, 2026-12-09).
