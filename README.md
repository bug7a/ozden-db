<img src="docs/images/logo.png" width="72" alt="The logo of Ozden DB: a database drawn in a dark square, one of its layers yellow">

# Ozden DB

A small, free editor of MySQL, PostgreSQL and SQLite databases for macOS, Windows and Linux: a download of 4 to 7 MB, with
defaults that keep your data safe. Tables, edits, SQL and SSH tunnels, in a quiet window that follows the light or dark look of the system (or the one you choose in Settings).

**[Download](https://github.com/bug7a/ozden-db/releases/latest)** · **[Website](https://bug7a.github.io/ozden-db/)**, with
a live demo of its real window

![Ozden DB: the rows of a table](docs/images/table-light.png)

## Why Ozden DB

- **Small**: the whole download is 4 to 7 MB (10 MB once installed on macOS). The window is the web view of the
  system, and the work is done in Rust.
- **A Save is all or nothing**: every change in one transaction, each row found by its primary key, in a strict
  `sql_mode`. When one change fails, none is written.
- **Never written over**: a cell another session changed after you read it stops the Save, so that work is not lost.
- **Asked first**: an `UPDATE` or `DELETE` of every row, a transaction left open, a delete that reaches other tables,
  an SSH server met for the first time: each waits for your yes.

The details are in [Your data](#your-data).

## What it does (v0.4)

- **The servers**: tested with MySQL 8.0 and 8.4, MariaDB 10.11 and 11.4, PostgreSQL 14, 16, 17 and 18, and SQLite
  (in the app: no server). On MariaDB a JSON column (a `LONGTEXT` with its `CHECK`) is edited as JSON.
- **Connections**: a list of servers (host, port, user, a database or all of them, TLS). A password is kept in the
  store of the system (the Keychain of macOS, the Credential Manager of Windows, the Secret Service of Linux), or asked
  each time: it is never written to a file. A connection that does not open stays selected with its error and
  **Edit the connection**; the one that was open stays open.
- **A read-only connection**: a box in its settings locks one connection (the live server), not the others. A lock
  stands beside its name, its rows are only read, and the SQL tab runs only what reads.
- **SQLite** (since v0.4): a connection can be a SQLite file of your computer (**Choose...**, or
  **New file...** to make an empty one): no password, no server. The same tree, grid, SQL tab, import and export; a
  table with no primary key is changed by its `rowid`. A `.sqlite`, `.sqlite3` or `.db3` file opens in Ozden DB with a
  double-click (a `.db` file with **Open With**): its saved connection, or a new one named after the file.
- **PostgreSQL** (since v0.4): a connection opens one database of the server (`postgres` when
  none is written); the tree shows its schemas, with their tables and views. The same grid, SQL tab, structure,
  import, export, TLS and SSH tunnel; a table with no primary key is only read.
- **The tree**: the databases of the server, their tables and views, with a filter.
- **An SSH tunnel**: a connection can go through an SSH server. The user logs in with a password, a key file (and
  its passphrase), or the keys of your SSH agent (`ssh-add`; on Windows the OpenSSH agent or Pageant): the agent signs,
  so Ozden DB never sees the key. The key of the SSH server is checked against `~/.ssh/known_hosts` and the keys you
  accepted in the app; a server met for the first time shows its fingerprint and waits for your yes, a changed key is
  refused.
- **The rows of a table**: 500 rows a page (the first and the last page a click away; the rows are counted again only
  when they may have changed), a `WHERE` condition (or **Filter by this value** from the menu of a cell: each one is
  added once), sorting by
  a column; **Stop** ends a page that takes long, and a newer page stops the query of the older one. Big numbers, decimals and dates
  are shown exactly as the server wrote them; `NULL` and binary values are marked. A binary cell takes a file
  (**Load from a file**), its whole value goes to a file (**Save to a file**), and a picture is shown in its window. **Structure** shows the columns
  (type, null, key, default, extra, comment), the foreign keys and the `CREATE` statement with its indexes.
- **A condition without SQL**: the first button in the `WHERE` field opens a window where each condition is a row: the
  column, what is asked of it (=, contains, between, in a list, is NULL…, by its type) and the value; `AND` and `OR`
  together stand in frames, which are the parentheses. The values of a list are read from the column and chosen with
  check boxes (for a foreign key: the key and the name of its row). The SQL is shown while you choose, and a condition
  you wrote by hand stays as you wrote it. It also says what is easy to miss: the hours of the last day are in, the rows
  with `NULL` are not (one press adds them). **Filter between…** and **Filter by a list…** in the menu of a cell open it
  with their row ready.
- **Changing the structure**: in Structure, **Change** adds a column or an index, drops an index, renames or drops
  the table; a column is changed with a double-click (or added after it, or dropped, with a right-click), and a new
  table is made from the tree (a right-click), its columns written in its dialog. A type is written as you like
  (`varchar(80)`, `enum('a','b')`), or taken from the list beside its field (the common types of the database; the
  length comes selected, to be written over). Each dialog shows the statement before you run it.
- **A new database, and the drop of one** (PostgreSQL: a schema): the **+** over the tree, or a right-click in it. Before
  a drop the window says how many tables and rows go, and you write its name. A database of the server itself, the one the
  connection opens with, and one that other databases or schemas need are not dropped. A SQLite file is never deleted.
- **Foreign keys**: right-click a cell to open the row it points at ("Open customers where id = 8") or the rows that
  point at it, each in a tab of its own with its condition.
- **The grid**: the arrows and Tab go from cell to cell; Shift and ⌘ (Ctrl) with a click or an arrow select more
  rows, ⌘A all of them; ⌘C copies the rows as tab-separated text (it pastes into a spreadsheet; one row: its cell),
  and the menu copies them with the column names too. Drag the edge of a column title to change its width; the tab
  keeps it. A title cut by its column shows its whole name under the mouse.
- **Editing**: double-click a cell, or press Enter or F2 on the selected cell (right-click it, or press the menu key:
  edit, set to NULL, undo, copy); a value of more lines opens in a field of more lines (Shift+Enter writes a line
  break, its own line breaks are kept). **Add row** puts a new row at the end (the cells it still needs are marked
  *required*); **Delete** (or the menu) marks the selected rows. The changed, new and deleted rows are colored until **Save**
  writes them all in one transaction, each row found by its primary key; **Show SQL** beside it shows the statements
  Save will run, their values written in, to read or copy first. Until then **Undo** (⌘Z) takes the changes back step by
  step, a **Discard** too, and ⇧⌘Z does them again. A view or a table with no primary key is
  read only, and the window says why.
- **The whole value**: a JSON cell opens in a window, its levels on lines of their own and its numbers exactly as the
  server wrote them, or as a **table** (when the table can keep every letter of it); **Apply** checks that it is still
  JSON. A cell that can not be changed here (a view, a result of
  a query) opens in the same window, to read and copy.
- **SQL**: a tab with an editor of SQL; it runs the selected text or all of it (⌘↵ / Ctrl+Enter), shows a result
  for each statement and the error of the one that failed. While you type it offers the tables, the columns (after
  `customers.` the columns of that table) and the functions of its database; after `JOIN customers c ON` it offers
  the condition of the foreign key between the tables (`c.id = o.customer_id`). **Open as SQL** beside the `WHERE` of
  a table opens the `SELECT` of the rows shown (its condition, its order, its page) in a new tab. **Stop** ends a long query. Each tab is a session of its own: `START TRANSACTION` in one run and `COMMIT` in
  another, with **Commit** and **Roll back** on the tab while a transaction is open. **History** lists
  the queries you ran on the connection (a query that may hold a password is never written).
- **Import**: **Import** under the rows of a table reads a CSV file (UTF-8): its first rows, whether the first row
  holds the names, its delimiter, and the column each value goes into.
- **Export**: the rows of a table (every page of its condition) or the result of a query, into a CSV file or SQL
  `INSERT` statements; a table also with its `CREATE TABLE` first (and its indexes), to make it again elsewhere. A query is run again for it, read only, so all its rows are written and nothing can change.
- **Export a database** (right-click it in the tree; PostgreSQL: a schema): its structure and its rows, only one of them, of
  all its tables or the ones you check, into one SQL file that is all of one moment, also while others write; a SQLite
  database also as a copy of its file. At the end the app says how many rows each table has and what is not in the file
  (users and permissions, for one).
- **Import a database** (the **+** over the tree): that file back, into a new database (SQLite: a new file), or only its rows
  into the tables of one that is there, all of them or none. Nothing that is there is written over, and an error or
  **Stop** leaves nothing. It takes the files Ozden DB wrote, whole and unchanged, of the same kind of database; another
  `.sql` file runs in the SQL tab.
- **Tabs**: the open tables (with their condition and the widths of their columns) and SQL tabs (with their text)
  come back when you open the connection again.
- **Settings**: the theme (System, Light, Dark, or Night blue, Warm brown, Forest green and Deep teal: dark on a colored ground,
  a number, a date, JSON, the key and a database each in a color of its own) and the size of the text (100%, 110% or
  125%: the whole window grows, as the zoom of a browser). A new theme is taken when the app starts again: it offers
  to do it now, and your tabs come back.
- **Keys**: ⌘R or F5 refresh, ⌘S save, ⌘Z / ⇧⌘Z undo and redo a change not saved, ⌘T a new query, ⌘, Settings, ⌘+ / ⌘− / ⌘0 the size of the text (Ctrl on
  Windows and Linux).

![The SQL tab](docs/images/query-light.png)

What comes next is in [plan.md](plan.md) (Turkish).

## Your data

Ozden DB writes only what you ask it to write, and it is careful with it:

- **A Save is one transaction**: each row is found by its primary key (one row, never more), and when one change
  fails, none is written. The values are sent as the text you typed, so a number is not rounded on the way.
- **A Save never writes over the work of another session**: a cell someone else changed after you read it stops the
  Save, and the error names the row and the column (a float and a JSON value are not compared; bytes by their size
  and their first bytes).
- **A Save refuses a value the server would change** (`"abc"` in a number, a text too long for its column), also on
  a server whose `sql_mode` is not strict.
- **A table that can not take changes back** (MyISAM, MEMORY...): the app asks before it saves more than one change,
  and when one fails it says how many stay written.
- **A delete that reaches other tables** (a foreign key with `ON DELETE CASCADE` or `SET NULL`): the app says what
  the server will do to their rows and asks before it saves.
- **An import** is one transaction too, and refuses a value the column can not take: nothing is written, and the
  error names the line of the file.
- **A change of the structure** is written by the app from what it read, never from a text as it is, and runs in a
  strict `sql_mode`: a new type that would cut a value fails and the value stays. A column the app can not write
  again exactly (a generated column, a default that is another expression) is locked: change it in the SQL tab.
- **The SQL tab** stops an `UPDATE` or a `DELETE` with no key in its `WHERE` and no `LIMIT` before it runs, and runs it
  only after your yes. Each SQL tab has a session of its own: a transaction you open stays open from one run to the
  next, is shown with Commit and Roll back, and is asked about before the tab, the connection or the window closes
  (⌘Q on macOS too). Whatever ends it takes it back, never commits it (the Quit of the Dock or a log out do not wait
  for a question: the server takes it back). A lost connection is said, never hidden. The warnings of the server are
  shown.
- **SQLite** keeps the same rules: a Save is one transaction and each statement must change exactly one row (found by
  its primary key, or its `rowid`); a cell another session changed is not written over; the SQL tab asks before an
  `UPDATE` or a `DELETE` that would read every row (SQLite has no `sql_safe_updates`: the app asks SQLite how it would
  run it). A file that is not there is an error, never a new empty database. A file may come from anybody (a mail, a
  download): its views and triggers may use only the functions of SQLite that change nothing (`trusted_schema` off),
  and no statement can write it into a broken file (the defensive mode of SQLite).
- **PostgreSQL** keeps them too: a Save is one transaction (it waits 10 s at most for a row another session holds, then
  saves nothing), each statement changes exactly one row found by its primary key, a cell another session changed is
  not written over; the SQL tab asks before an `UPDATE` or a `DELETE` that would read its whole table (the app asks
  the server for its plan, which runs nothing). A change of the structure is one transaction, and a new type of a
  column that would change a value (a text cut, a number rounded) is stopped before it runs.
- **A read-only connection** writes nothing, and the lock is not only in the buttons: the core refuses a Save, an
  import, a change of the structure and every statement that does not read; under it a SQLite file is opened read only,
  and a server is asked to make every transaction `READ ONLY`, so a function that writes fails too. It keeps you from a
  mistake; for a server the sure lock is still a user that may only read.
- Reading, the tree and an export never write.

A database is precious all the same: **back it up before you change the data of a live server** (a right-click on a database exports it), and try a change on
a copy first. The app is given as it is, without a warranty (the Apache License 2.0).

## Getting it

Download the file of your system from [the latest release](https://github.com/bug7a/ozden-db/releases/latest) (4 to
7 MB): macOS the `.dmg` (`aarch64`: Apple Silicon, `x64`: Intel), Windows the `-setup.exe` or the `.msi`, Linux the
`.deb`, the `.rpm` or the `.AppImage`.

On Windows it is in the [Microsoft Store](https://apps.microsoft.com/detail/9PLJ5MVM6JXT) too: installed from there, it
needs no SmartScreen step and updates by itself.

On Linux it is in the [Snap Store](https://snapcraft.io/ozden-db) too (amd64 and arm64; it updates by itself):
`sudo snap install ozden-db`. To keep the passwords in the Secret Service, to use the keys of `~/.ssh` and to open
files on a USB drive, connect its permissions once:

```sh
sudo snap connect ozden-db:password-manager-service
sudo snap connect ozden-db:ssh-keys
sudo snap connect ozden-db:removable-media
```

To try it without a server, press **Try a sample** on the first screen (or **Sample shop** in the dialog of a SQLite
connection; since v0.4.2): the app makes a small shop (customers, products, orders and the links
between them) in a SQLite file of its own and opens it. The same file is beside the installers of a release too
(`sample-shop.sqlite`), to look at without installing.

To build it from the source:

1. [Rust](https://rustup.rs/) 1.90 or newer, and the Tauri CLI: `cargo install tauri-cli --version "^2"`.
2. On Linux, the packages of Tauri: <https://tauri.app/start/prerequisites/>.
3. The source, and in its folder:

```sh
git clone https://github.com/bug7a/ozden-db.git
cd ozden-db
cargo tauri dev      # the app, opened from the source
cargo tauri build    # the installer of this system, in target/release/bundle/
```

**The app is not signed** with a certificate yet, so the system asks once before it opens it:

- **macOS**: "Ozden DB can't be opened": open System Settings → Privacy & Security, and press **Open Anyway** under
  the message about Ozden DB.
- **Windows** (a file of a release, not the Store): SmartScreen says "Windows protected your PC": press **More info**, then **Run anyway**.
- **Linux**: the AppImage needs the right to run: `chmod +x Ozden*.AppImage`.

## Made with

Ozden DB is made by [Buğra Özden](https://bug7a.github.io/) with the tools of one family, all free and open source:

| Tool | What it does here |
|---|---|
| [basic.js](https://bug7a.github.io/basic.js/) | The whole window in plain JavaScript: DOM objects made directly, no markup, no CSS to write, no build step. |
| [OzdenUI](https://bug7a.github.io/js-components/) | The components of the window (the grid, the SQL editor with its completion, the dialogs, the tabs), in their minimal look. |
| [OzdenUI for Tauri](https://bug7a.github.io/ozdenui-tauri-template/) | The template of a desktop app like this one: an OzdenUI page for the window, Rust for the work. Start your own app from it. |
| [OzdenUI skill](https://github.com/bug7a/ozdenui-skills) | Teaches your AI coding tool (Claude Code, Codex, Cursor...) to build interfaces with OzdenUI and basic.js. |
| [Tauri](https://tauri.app/) and Rust | The desktop app (small installers, the window of the system) and the work with the database. |

The same list is in the app: the ⓘ button at the right of the tool bar (About).

## How it is made

| Part | What |
|---|---|
| `ui/` | The window: a page written with [basic.js](https://bug7a.github.io/basic.js/) and the [OzdenUI](https://bug7a.github.io/js-components/) components in their minimal look. Plain JavaScript, no npm, no build step. |
| `core/` | `ozden-db-core`: the databases, without a window. Each kind of database is a driver (`core/src/mysql.rs`, on [mysql_async](https://crates.io/crates/mysql_async); `core/src/postgres.rs`, on [tokio-postgres](https://crates.io/crates/tokio-postgres); `core/src/sqlite.rs`, on [rusqlite](https://crates.io/crates/rusqlite) with SQLite in it); the SSH tunnel (`core/src/tunnel.rs`, on [russh](https://crates.io/crates/russh)); the export (`core/src/export.rs`). |
| `src-tauri/` | The app ([Tauri 2](https://tauri.app/)): the commands the page calls, the saved connections, the passwords, the query history. |
| `docs/api.md` | The commands between the page and the app, and how another database or a web version would join. |

The page talks to the other side in one place, `ui/backend.js`, with JSON only; the core does not know Tauri. So a
new kind of database is a new driver, and a web version is a web server over the same core with one changed function
in the page ([docs/api.md](docs/api.md)).

In a browser (any local web server), the page runs with sample answers (`ui/sample.js`): its look can be tried without
Rust and without a database.

## The checks

The tests that use a database need **the test servers of the project**: a MySQL of its own, on port 3307, with its own
data folder and the sample data of `tools/sample-shop.sql`, and a PostgreSQL 18 of its own on port 5433
(`tools/sample-shop-postgres.sql`). They never touch another MySQL or PostgreSQL server of the computer.

```sh
./tools/test-mysql.sh start            # MySQL 8.4 (Homebrew: brew install mysql@8.4), port 3307
./tools/test-postgres.sh start         # PostgreSQL 18 (Homebrew: postgresql@18, or PG_BIN), port 5433
cargo test --workspace                 # the code, the drivers on the test servers, the page and the app together
cd src-tauri && cargo run --features window-check   # the page played in its real window: WINDOW CHECK: ALL PASS
./tools/test-mysql.sh stop
./tools/test-postgres.sh stop
```

On Windows the test servers are `tools\test-mysql.ps1` and `tools\test-postgres.ps1` (the same commands; MySQL is
the ZIP of MySQL 8.4, its `bin` folder in `MYSQL_BIN`; PostgreSQL the ZIP of PostgreSQL 18 of EnterpriseDB, its
`pgsql\bin` folder in `PG_BIN`):

```powershell
$env:MYSQL_BIN = "C:\mysql-8.4.11\bin"
powershell -ExecutionPolicy Bypass -File tools\test-mysql.ps1 start
$env:PG_BIN = "C:\postgresql-18.7\pgsql\bin"
powershell -ExecutionPolicy Bypass -File tools\test-postgres.ps1 start
```

The tests of SQLite (`core/tests/sqlite.rs`) need no server: a file of their own in the folder for temporary files.
To try the app with SQLite, `./tools/test-sqlite.sh make` (`tools\test-sqlite.ps1 make` on Windows) makes
`.test-sqlite/shop.sqlite`: the same shop (`tools/sample-shop-sqlite.sql`), made anew each time.

The SSH tunnel is tested without an SSH server of the computer: the tests and the window check start a small SSH
server of their own (`core/src/ssh_test_server.rs`, on a free port of 127.0.0.1, only while they run), and on macOS
and Linux an SSH agent of their own (a socket in their folder): your agent and your keys are never touched.

`OZDEN_DB_TEST_MYSQL=host:port` and `OZDEN_DB_TEST_POSTGRES=host:port` point the tests at another server that holds
the same sample data. The GitHub workflow `tests.yml` runs them on Linux and macOS (a MySQL 8.4 and a PostgreSQL 18
of its own) and the tests without a server (SQLite too) on Windows; `servers.yml` runs them and the window check on
Linux against MySQL 8.0, MariaDB 10.11 and 11.4, and PostgreSQL 14, 16 and 17 (containers with the same sample data).

## License

Apache License 2.0: [LICENSE](LICENSE), [NOTICE](NOTICE). Free to use, change and share.

Made by [Bugra Ozden](https://bug7a.github.io/). Developed with the help of Claude Code (Anthropic).
