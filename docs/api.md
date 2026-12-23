# Ozden DB: the commands of the page

The page talks to the other side only through `Backend.call(command, args)` in `ui/backend.js`. A command takes one
JSON object and answers with JSON; an error rejects the promise with **a text for the person** (the page shows it as
it is: `"Error 1054 (42S22): Unknown column 'emial' in 'where clause'"`).

The same list is three things that must stay together:

| Where | What |
|---|---|
| `ui/backend.js` | the functions the page calls (`Backend.tablePage()`...) |
| `src-tauri/src/connections.rs`, `settings.rs`, `history.rs` | the commands of the app (`#[tauri::command]`, in `generate_handler!` of `main.rs`) |
| `core/src/lib.rs` | the shapes of the data and the `Driver` of a kind of database (no Tauri in it) |

`cargo test` (`src-tauri/tests/project.rs`) checks that every command the page calls is a command of the app, and that
every command of the app is called by the page. `ui/sample.js` answers the same commands in a browser.

## The names

- The keys are **camelCase** in JSON (`useTls`, `hasChildren`, `orderBy`); Rust names them in snake_case and serde
  changes them. The arguments of a command too: `keep_password` in Rust is `keepPassword` from the page.
- **Every number and date of a cell is a text**: the server writes it, so a `BIGINT` over 2^53 or a `DECIMAL` reaches
  the page without a change (a JavaScript number would round `9007199254740993` to `...992`).

## The shapes

```text
Connection      { id, name, kind, host, port, user, file, database, useTls, keepPassword, ssh, readOnly }
                  id: "" for a new one; kind: "mysql" | "postgres" | "sqlite"; database: "" = all the databases
                  of a MySQL server; the one database of a PostgreSQL connection ("" = postgres)
                  file: the database file of "sqlite" ("~/" = the home folder), "" for a server; a file has no
                  host, port, user, password or SSH (Save keeps keepPassword false and ssh null)
                  ssh: null, or the SSH server it goes through (host and port are then the database server as
                  the SSH server sees it: 127.0.0.1 is the SSH server itself)
                  readOnly: true, nothing is written through it (false when it is missing)
Ssh             { host, port, user, keyFile, useAgent }
                  keyFile: a private key file ("~/" = the home folder); "": a password
                  useAgent: true, the keys of the SSH agent of the computer (keyFile and sshSecret are not used;
                  SSH_AUTH_SOCK on macOS and Linux, on Windows the OpenSSH agent, then Pageant). false when it is
                  missing (a file of v0.3)
Settings        { kind, host, port, user, file, database, useTls, ssh, readOnly }     (a Connection without id, name, keepPassword)
TreeNode        { name, kind: "database" | "table" | "view", hasChildren }
Column          { name, kind: "number" | "text" | "date" | "json" | "binary", typeName, isKey, isNullable,
                  defaultValue, isAuto, choices, baseType }
                  typeName: as the server names it ("int unsigned", "decimal(12,2)"); defaultValue: null = none
                  (a column of a query result has none); isAuto: the server gives the value (AUTO_INCREMENT)
                  choices: the values of an ENUM in their order (MySQL: its type, PostgreSQL: pg_enum); left
                  out for the other columns
                  baseType: the type that keeps the values when typeName only names it (the base of a domain of
                  PostgreSQL, ANY of SQLite); left out for the others
Cell            null | "text" | { binary: <count of bytes>, hex: "<the first bytes>" }
TableInfo       { database, table, kind: "table" | "view", columns: [Column], key: [column names],
                  canEdit, readOnlyReason, engine, isTransactional, keptByTriggers: [text],
                  foreignKeys: [ForeignKey], referencedBy: [ForeignKey] } readOnlyReason: "" when canEdit
                  engine: "InnoDB", "MyISAM"... ("" for a view); isTransactional: a Save is all or nothing
                  keptByTriggers (MySQL): the tables a trigger of it names that can not take changes back
                  ("log_lines (MyISAM)"): what a failed Save or import made its triggers write there stays
                  foreignKeys: its columns that point at other rows; referencedBy: the keys that point at its rows
                  (a key of a table that points at its own rows is in both)
ForeignKey      { name, database, table, columns, referencedDatabase, referencedTable, referencedColumns,
                  onDelete, onUpdate, comparesAsReferenced } referencedColumns: in the order of columns; onDelete / onUpdate: "CASCADE",
                  "SET NULL", "SET DEFAULT", "RESTRICT" or "NO ACTION" (what a delete or a change of a key does
                  to the rows that point at it); comparesAsReferenced: SQLite, left out when false: the two columns
                  compare a text otherwise (NOCASE, a number and a text), and the key compares as the referenced one
LinkAsk         { columns: [name], values: [Cell], types: [typeName], key: ForeignKey or null }   the columns of the other
                  table and the values its rows must have; types: of the column each value is of ([]: not known; "TEXT" for
                  one of numberTexts); key: one of referencedBy when its rows point at this one (null: this row points at it)
PageRequest     { database, table, filter, orderBy, descending, offset, limit, knownTotal, cancelKey, skipCount, listedFor }
                  filter: the text after WHERE ("" = all rows); orderBy: "" = the order of the key; limit <= 1000
                  (a column of orderBy is followed by the key: rows of the same value keep one order across pages)
                  knownTotal: the count of the rows of this condition the page got before (a page turn, a sort;
                  null: count them): the server does not count them again while the rows it reads agree with it
                  cancelKey: the key cancel_query stops the page by while it is read (a key of its own for each
                  page: a Stop that comes late never stops the next one; "": none)
                  skipCount: true: no COUNT (a short list to choose from), total is the rows read
                  listedFor: the ForeignKey whose value is chosen from these rows (null: none), for unreached
TablePage       { info: TableInfo, rows: [[Cell]], total, offset, orderBy, millis, numberTexts, unreached }
                  orderBy: the column of the order: the one of the request, or "" when the table has it no more (a
                  tab keeps the name of a column renamed or dropped since: the key, ascending); json, xml and the
                  geometric types of PostgreSQL are ordered by their text
                  Rows with the same value of it follow the key, so each row is on one page. A table with no key:
                  PostgreSQL orders them by their place (ctid), MySQL by all their values (the numbers and the dates,
                  then a hash of the others); the rows of a page without an order come as they are stored
                  numberTexts: only SQLite, left out when empty: [[row, column]] the texts that read as a number
                  in a column without a type ('5' beside 5; the grid shows both as 5)
                  unreached: only SQLite, left out when empty: [row] the rows the column of listedFor can not point at
                  (it would keep their key as the key of another row, or as none)
FilterColumn    { name, kind, typeName, baseType }           a column of the table, as its Column has them
FilterRow       { isOr, column, ask, values: [text], withNull }   a condition of the window of the WHERE
                  isOr: an OR joins it to the ones before it, else an AND (not read in the first one). Conditions
                  joined with AND go together: beside an OR they stand in parentheses
                  ask: "equals", "notEquals", "inList", "notInList" (a number, a date, a text), "less", "lessOrEqual",
                  "greater", "greaterOrEqual", "between" (a number, a date), "contains", "startsWith", "endsWith" (a
                  text: its % and _ are letters), "isNull", "isNotNull" (every kind), "sql" (column "": the text of
                  the person, in parentheses beside others)
                  values: one, two ("between"), the chosen ones (a list) or none (NULL). "between" with days in a
                  column that keeps the hours: to the end of the last day (>= the first AND < the day after)
                  withNull: the rows whose column is NULL too (... OR column IS NULL)
FilterText      { filter, errors: [text] }                   errors: "" or why, one for each row; filter is the text
                  after WHERE, "" while a row is wrong
ValuesRequest   { database, table, column, search, limit, cancelKey }   search: only the values that hold it; cancelKey:
                  as in PageRequest
ColumnValues    { values: [text], hasMore }                  NULL is not among them
DatabaseExport { database, content, tables }   content: "all" (the structure and the rows), "structure" or "rows"; tables: the
                names of the tables and views (null: all of them, with what may be made meanwhile)
DatabaseExported { tables: [{ name, rows }], notes }   notes: [a sentence for the person]
DumpFile        { kind, content, source, name, tables, rows }   what a file of export_database says of itself: kind "mysql"...,
                content as in DatabaseExport, source "shop (MySQL 8.4.11)", name "shop"
DatabaseImported { tables: [{ name, rows }], notes }   as DatabaseExported: what was made or filled
DatabaseContent { tables, views, rows, hasMoreRows, others, lockedReason }   others: ["2 functions", "1 event"]; hasMoreRows:
                  rows is a part of them (the count was cut); lockedReason: why it can not be dropped ("": it can)
RowChange       { key: [the values of info.key, as the page got them], values: [CellEdit],
                  old: [CellEdit: the cells as the page read them (at least the changed ones); may be
                  empty] }  The changed cells are compared; SQLite compares every cell of a table it finds by its
                  rowid (VACUUM gives its rows new numbers)
CellEdit        { column, value, file, bytesStart, isText }  value: a text, null = NULL. file: the token of keep_cell_file
                  (a new value: the bytes of a file the app keeps; value is null). bytesStart: { binary, hex } (an
                  old value of bytes: its size and the hex of its first bytes, all the page has of it). isText:
                  a copied value of numberTexts: SQLite keeps it a text (a column with a type makes of it its kind)
CellRequest     { key: [the values of info.key], column, bytesStart: { binary, hex } }  a cell of bytes whose whole
                  value is read; it must still have the size and the first bytes the page shows
TableEdits      { keyColumns: [the names of info.key as the page read them; may be empty: not checked],
                  updates: [RowChange], inserts: [[CellEdit]], deletes: [[the values of info.key]],
                  deletedOld: [[CellEdit]: the cells of each deleted row as the page read them, in the
                  order of deletes; may be empty: then nothing is compared], isAgain }
                  a new row names only the columns it was given (the others take their defaults). isAgain: the same
                  changes again after an error that began with SAVE_IN_DOUBT
TableStructure  { database, table, kind, columns: [{ name, typeName, isNullable, isKey, defaultValue, extra,
                  comment, definition, lockedReason }], indexes: [Index], foreignKeys, referencedBy, createSql,
                  engine }  foreignKeys, referencedBy: as TableInfo has them
                  createSql: SHOW CREATE TABLE; definition: the ColumnDefinition the dialog of a column edits, or
                  null when the column is locked (a view, a generated column, a default of another expression, a
                  spatial type...): lockedReason says why, and it is changed in the SQL tab
Index           { name, columns, isUnique, indexType }      name "PRIMARY": the primary key; a column "name(10)":
                  the first 10 characters; indexType: "BTREE", "FULLTEXT"...
ColumnDefinition { name, typeName, isNullable, default: Default, isAuto, onUpdate, comment, charset, collation }
                  typeName: "varchar(80)", "decimal(12,2) unsigned", "enum('a','b')"; onUpdate: "" or
                  "CURRENT_TIMESTAMP(n)"; charset, collation: "" = the ones of the table (kept as they are)
Default         { kind: "none" } | { kind: "null" } | { kind: "text", value } | { kind: "expression", value }
                  expression: only the time of now ("CURRENT_TIMESTAMP", "CURRENT_TIMESTAMP(3)")
SchemaChange    { action: "addColumn", column: ColumnDefinition, after }   after: null the end, "" first, a name
                | { action: "changeColumn", name, column: ColumnDefinition }   name: the column as it is now
                | { action: "dropColumn", name }
                | { action: "addIndex", name, columns: ["city", "name(10)"], isUnique }   name "": the server's
                | { action: "dropIndex", name }                  not "PRIMARY"
                | { action: "renameTable", newName }
                | { action: "dropTable" }
                | { action: "createTable", columns: [ColumnDefinition] }   table is the new name: its key id
                                              (INT UNSIGNED AUTO_INCREMENT, the primary key), then the columns
                                              (none: [] or no key); none named id, no two with one name
CsvPreview      { delimiter, header: [names], rows: [[text or null]], stamp }   header: [] when the first row is not
                  names; rows: the first 10 after it; stamp: what tells the file from the same one changed later (its size
                  and the time of its last change), for import_csv
CsvImport       { database, table, options: { delimiter, hasHeader }, columns: [column name or null] }
                  columns[i]: the column of the table value i of a row goes into (null: it is not imported)
HistoryItem     { connectionId, database, sql, ranAt }       ranAt: milliseconds since 1970
QueryResult     { hasRows, columns: [Column], rows: [[Cell]], rowCount, affectedRows, lastInsertId, warnings }
                  rows: the first 1000; rowCount: all the rows the server sent; warnings: their count
QueryRun        { results: [QueryResult], error, millis, everyRow, warnings, notice, answerLost, sessionNote,
                  inTransaction }
                  error: null, or the error of the statement that stopped the run (the results before it are kept)
                  everyRow: the run stopped before its one statement, which may change every row (see run_query)
                  warnings: ["Warning 1292: ..."], the texts of the warnings of the last statement
                  notice: null, or what happened to the whole run (a transaction it left open was taken back; the
                          connection of the session was lost; PostgreSQL: a COMMIT that saved nothing)
                  answerLost: the connection was lost before the last statement was answered: it may be done or not (a
                          COMMIT too, so the page does not say that nothing is saved)
                  sessionNote: null, or that the run went on in a new session, as the old one was lost since the last
                          run (not an error: the run did its work)
                  inTransaction: a run in a session leaves a transaction open in it (false for a run of the pool)
```

## The commands

### The saved connections

| Command | Arguments | Answer |
|---|---|---|
| `list_connections` | | `[Connection]` |
| `save_connection` | `connection`, `password`, `sshSecret` | the saved `Connection` (a new one gets its `id`) |
| `delete_connection` | `id` | `null` (its kept secrets and its history are forgotten too) |
| `test_connection` | `settings`, `password`, `sshSecret`, `id`, `acceptedHostKey` | the version of the server (`"8.4.3"`; SQLite: the version of its library, `"3.50.2"`) |
| `new_sqlite_file` | `path` | `null`: an empty SQLite database at `path` (a file that is there already is an error: it is never written over) |
| `sample_sqlite_file` | none | the path of the sample database: `sample-shop.sqlite` in the folder of the data of the app (`OZDEN_DB_CONFIG_DIR` too), made the first time from `tools/sample-database.sql` (a small shop without the test tables, built into the app: about 7 KB); later the same file, with what the person changed in it. The page opens it with a connection named `Sample shop` (**Try a sample** on the first screen, **Sample shop** in the dialog of a SQLite connection) |

- The list is `connections.json` in the folder of the settings of the app (`OZDEN_DB_CONFIG_DIR` puts it elsewhere).
  **A password is never in that file**: when `keepPassword` is true it is in the store of the system (the Keychain of
  macOS, the Credential Manager of Windows, the Secret Service of Linux), under the name `io.github.bug7a.ozden-db`.
- `password: null` keeps a kept password as it is (an edit that does not change it); `keepPassword: false` forgets it.
  `sshSecret` is the password of the SSH user, or the passphrase of the key file: kept with the same box, under
  `<id>:ssh` in the store of the system. With the SSH agent there is none (a kept one is forgotten at Save).
  The store is asked only for a connection that keeps its passwords, or kept them before: a Linux without a Secret
  Service opens a SQLite file, and asks the password of a server each time. The files of the settings are written as
  `<name>.part` and moved at the end: a full disk leaves the old list whole.
- `test_connection` opens a connection and closes it. `password: null` with the `id` of a saved connection uses its
  kept password (`sshSecret: null` its kept SSH secret); `id: ""` is a connection not saved yet.
- **The key of an SSH server** is checked before anything is sent: it must be in `~/.ssh/known_hosts` (only read) or
  in `known_hosts` of the folder of the settings (the keys the person accepted in the app). An unknown key is the
  error `"SSH_UNKNOWN_HOST_KEY <fingerprint> <algorithm>"`: the page shows the fingerprint, and when the person
  trusts it, it calls the command again with `acceptedHostKey: "<fingerprint>"`, which writes it to that file. A key
  that is not the one written there is refused (someone may stand between the app and the server).
- **A read-only connection** (`readOnly`, `core/src/read_only.rs`): `connect()` puts `ReadOnlyDriver` before the
  driver. `table_page` and `table_info` answer with `canEdit: false`, and `save_changes`, `import_csv`,
  `change_schema`... are an error (`"This connection is read only: ..."`). `run_query` runs only a statement whose first
  word reads (`ALLOWED_WORDS`), and no `SET` or `BEGIN` that opens the lock. Under it the session is locked too: SQLite
  opens the file read only; MySQL has `SET SESSION TRANSACTION READ ONLY` on every connection and before every run,
  PostgreSQL `default_transaction_read_only` before every statement, so a function that writes is refused by the server.

### An open connection

`open_connection` gives a **handle**, a number that names the connection in every other command. A handle that is
closed or unknown gives the error "The connection is closed: open it again."

| Command | Arguments | Answer |
|---|---|---|
| `open_connection` | `id`, `password`, `sshSecret`, `acceptedHostKey` | `{ handle, serverVersion }` |
| `close_connection` | `handle` | `null` |
| `tree_children` | `handle`, `path` | `[TreeNode]`: `path: []` the databases, `[database]` its tables and views |
| `table_page` | `handle`, `request: PageRequest` | `TablePage` |
| `table_structure` | `handle`, `database`, `table` | `TableStructure` |
| `database_columns` | `handle`, `database` | `[{ table, tableSql, name, nameSql, typeName }]`: every column of its tables and views (at most 20 000), the names the SQL editor offers; `...Sql`: the name as a query of that kind must write it, in quotes only when it needs them (`"Users"`, `` `order` ``) |
| `database_foreign_keys` | `handle`, `database` | `[ForeignKey]`: the foreign keys of its tables (at most 5 000), the `JOIN ... ON` the SQL editor offers |
| `page_sql` | `handle`, `request` (as `table_page`) | the `SELECT` of the rows of that page (its condition, its order with the key, its `LIMIT` / `OFFSET`), a text for a new SQL tab: Open as SQL |
| `row_filter` | `handle`, `link: LinkAsk` | the condition (a text) of the rows a link opens |
| `search_filter` | `handle`, `columns`, `text` | the condition of the rows whose columns hold the text (a part of a value, as a text, the case not counted where the server can: `ILIKE` of PostgreSQL); `""` for an empty text: the list of the rows a foreign key can point at |
| `value_filter` | `handle`, `filter`, `column`, `typeName`, `value: Cell` | "Filter by this value": the condition of the rows whose column (of the type `baseType`, else `typeName`, of its `Column`) has the value (`IS NULL` for null), as `filter AND ...` when filter is not "": in parentheses when it is not a plain list joined with `AND`, and as it is when it has the condition already (its line comments, `--` and `#` of MySQL, go first: the WHERE field is one line, a comment would hide the rest) |
| `filter_text` | `handle`, `columns: [FilterColumn]`, `rows: [FilterRow]` | `FilterText`: the conditions of the window of the WHERE written in the SQL of the kind |
| `filter_rows` | `handle`, `columns: [FilterColumn]`, `filter` | `[FilterRow]`: the text after `WHERE` read back as the conditions of the window; a part that is none of them stays as it was written, in a row of SQL (`ask: "sql"`) |
| `column_values` | `handle`, `request: ValuesRequest` | `ColumnValues`: the values of a column, each text once (a column of SQLite without a type keeps 5 and '5' apart), in their order, for a list of a condition (not of a column of bytes or of JSON; MySQL: no text over 64 KB) |
| `save_changes` | `handle`, `database`, `table`, `edits: TableEdits` | the count of the changed, new and deleted rows |
| `save_sql` | `handle`, `database`, `table`, `edits: TableEdits` | the statements `save_changes` would run, their values written in (a text): Show SQL |
| `schema_sql` | `handle`, `database`, `table`, `change: SchemaChange` | the statement the change would run (a text) |
| `change_schema` | `handle`, `database`, `table`, `change: SchemaChange` | `null` |
| `database_content` | `handle`, `database` | `DatabaseContent`: what is in a database (PostgreSQL: a schema), counted, and why it can not be dropped |
| `database_sql` | `handle`, `database`, `change` (`"create"`, `"drop"`) | the statement of a new database, or of the drop of one (a text) |
| `change_database` | `handle`, `database`, `change` (`"create"`, `"drop"`) | `null` |
| `run_query` | `handle`, `database`, `sql`, `allowEveryRow` (default false), `session` (default `""`: no session) | `QueryRun` |
| `cancel_query` | `handle`, `session` (default `""`; or the `cancelKey` of a page) | `true`: the running query was asked to stop; `false`: none was running yet |
| `close_query_session` | `handle`, `session` | nothing: the session ends, a transaction still open in it is taken back |
| `export_table` | `handle`, `request: PageRequest`, `format`, `path` | `{ rows, retyped }`: the count of the rows written; `retyped`: the columns of a CSV file of SQLite whose values an import of it would give another type (empty for the others) |
| `export_query` | `handle`, `session` (default `""`: no session), `database`, `sql`, `format`, `path` | `{ rows, retyped }` (`retyped` is empty) |
| `export_database` | `handle`, `request: DatabaseExport`, `path`, `work` | `DatabaseExported`: the rows of each table, and what is not in the file |
| `copy_database` | `handle`, `path`, `work` | `null`: the file of a SQLite database is copied |
| `read_database_file` | `path` | `DumpFile`: what a file of `export_database` says of itself (its first and last lines) |
| `import_database` | `handle`, `database`, `path`, `work` | `DatabaseImported`: the file in the new database `database`, or (a file of only the rows) its rows in the tables of the one that is there |
| `import_to_sqlite_file` | `path`, `newPath`, `work` | `DatabaseImported`: the file of a SQLite database in a new file (no connection) |
| `work_progress` | `work` | `{ step, rows, percent }`: how far a work is (`percent` `null`: how much there is in all is not known); `null`: it does not run |
| `stop_work` | `handle` (`null`: a work without a connection), `work` | `true`: it was asked to stop, its command fails with `It was stopped.`; `false`: it does not run |
| `preview_csv` | `path`, `delimiter` (`""`: found from the first row that has a value, quotes counted), `hasHeader` | `CsvPreview` (an error: the dialog opens all the same, to choose another delimiter) |
| `import_csv` | `handle`, `import: CsvImport`, `path`, `stamp` (of the `CsvPreview` the columns were chosen from) | the count of the rows written; a file that changed since, or changes while it is read, is refused: the error begins with `CSV_CHANGED ` |
| `keep_cell_file` | `path` | `{ token, name, binary, hex }`: the app reads the file (at most 64 MB) and keeps it until a Save writes it into a cell (`CellEdit.file`); the page gets its name, its size and the hex of its first 16 bytes, never its bytes |
| `save_cell_file` | `handle`, `database`, `table`, `cell: CellRequest`, `path` | the size written: the whole value of the cell into the file (a `.part` file first, then its name) |
| `cell_picture` | `handle`, `database`, `table`, `cell: CellRequest` | the whole value of the cell (at most 16 MB) as an `ArrayBuffer` of the page (`tauri::ipc::Response`): the picture of the value window |

- `open_connection` with `password: null` uses the kept password. The page asks the person when there is none.
  With an SSH server, the core opens a tunnel first (`core/src/tunnel.rs`): it listens on a free port of 127.0.0.1
  and sends each connection of the driver through the SSH session; it checks at once that the SSH server reaches
  the database server. TLS through a tunnel checks the certificate against the real host. A session that is lost (a
  network that went away and came back) is logged in again by the next connection of the driver, with the same
  check of the key: the SSH secret stays in memory while the connection is open.
- `table_page` reads only the first 16 bytes of a column of files (BLOB, BINARY, VARBINARY, bytea) and its size, all
  the grid shows: a page of 500 photos must not come whole. `filter` is **one expression**. A `;` outside a text, a name or a comment is refused before anything
  runs (`core/src/sql.rs`), so the field of the condition can never start another statement.
- `row_filter` writes the condition a link of a foreign key opens a table with (`` `id` = '8' ``): the names quoted, a
  text in quotes (a quote written twice), a text with a backslash or a control character as the hex of its UTF-8
  bytes (`_utf8mb4 X'...'`), bytes as their hex (`X'...'`), so it means the same in every `sql_mode`. A NULL value,
  and bytes the page has only the first of (more than 16), point at no row it can find: an error. With a `key` that
  `comparesAsReferenced` the rows are looked for through the referenced table (`EXISTS (...)`): SQLite compares a key as
  the referenced column does, so `"kind" = 'ABC'` would show fewer rows than a deleted row takes with it. SQLite asks
  for the text '5' when the value is of a column of texts (`types`): a column without a type keeps 5 and '5' apart. The
  list of a key offers only the rows its column can point at (`listedFor`, `unreached`): a column of numbers makes 5 of
  '05', and that is the key of another row. SQLite says it itself: both columns are made again in a database in the
  memory, and each key is saved there (`core/src/sqlite_reach.rs`).
- **SQLite reads a name in double quotes that is no column as a text**; a statement or a condition the person writes does not
  (`core/src/sqlite_names.rs`, as the `sqlite3` program since 3.41): `WHERE "stauts" <> 'done'` is an error, not every
  row, and a column a view or a trigger uses is not dropped. A view or a trigger of the file with such a text works;
  the names of the statement that reads it stay names, and before an ALTER TABLE such texts are written in single quotes
  (a new column `active` would be what the view means by `"active"`).
- `save_changes` writes **all the edits or none** (one transaction): the changed cells, then the deleted rows, then
  the new rows. A row is found by the values of its primary key; when one is not found (changed or deleted since it
  was read), or a new row is refused (a value it needs), nothing is saved and the error says so. Each changed cell is
  also compared with its value in `old` (`<=>`, a text in a binary collation, so the case of a letter counts): a cell
  another session changed since it was read is not written over, and the error names the row and the column. A
  float and a JSON value are not compared (their text is not always the value written); bytes are compared by their
  size and their first 16 bytes (`bytesStart`), all the page has of them. A table with no primary key, and a view,
  can not be changed: `info.canEdit` is false and `readOnlyReason` says why.
  A column of bytes (BLOB, BINARY, VARBINARY, bytea, a BLOB of SQLite) takes only a file (`CellEdit.file`) or NULL,
  never a text; a file goes only into such a column (not a BIT or a shape of MySQL). The app puts the bytes of the
  file into the edit before the driver sees it (`src-tauri/src/cell_files.rs`): a token it keeps no more (the app
  was opened again, more than 256 MB of files chosen since) stops the Save with a text that asks for the file again.
  The kept files of a Save are let go when it is written.
  A Save runs in a **strict** `sql_mode` (`STRICT_ALL_TABLES` added for its time): a server without a strict mode
  would write 0 for `"abc"` in a number or cut a long text with only a warning; a Save refuses such a value.
  **A value its column would keep as another one is refused before it is sent** (`core/src/written.rs`, the one gate of
  a Save, an import and a default, for the three kinds of database): a server changes many texts with no error, in a
  strict mode too. `12.345` in a `DECIMAL(8,2)`, `10:00:00.6` in a `DATETIME`, a time in a `DATE`, a zone in a column
  that keeps none, a day that may be read as another one (`11.12.2026`), a number past the 64 bits of SQLite, the spaces
  at the end of a longer text, `-1` in an `oid`... The error names the column, the value and the reason
  (`"price" would not keep 12.345 as it is: decimal(8,2) keeps 2 digits after the dot.`). The same value in another form
  is taken (`12.500`, `1.2e1`). A `FLOAT` and a `DOUBLE` keep the nearest number they have.
  A `JSON` of MySQL keeps a number with a dot or past 64 bits as a `DOUBLE`, with no error: a Save (and an import) of
  a JSON with a number it would change (`123456789.123456789`, kept as `123456789.12345679`) is refused, with the
  number and what MySQL would keep (a text, `"123456789.123456789"`, keeps all its digits). The Table view of the value
  window does not take a number JavaScript would round (`exactNumbers` of the kit's JsonEditor): it is written in Text.
  MariaDB keeps a JSON as its text. A JSON of MySQL and a `jsonb` keep only one value of **a key written twice** in an
  object: such a JSON is refused too (`json_text.rs`; a `json` of PostgreSQL keeps its text). A number that is no value
  of an `ENUM` or a `SET` is refused: MySQL would take `2` in an `ENUM('new','done')` for its second value, `'done'`.
  A Save (an import and a change of the structure too) adds `NO_AUTO_VALUE_ON_ZERO`: a 0 given as the id of a new row
  stays 0, no id still gets the next number; Show SQL writes that mode when a new row has a 0 there.
  On a table that can not take changes back (`isTransactional` false: MyISAM, MEMORY...) each change is written at
  once: the page asks before a Save of more than one, and the error of a failed one tells how many stay written.
  On a table whose triggers write into such a table (`keptByTriggers`) the error and Show SQL say that what they
  wrote there stays.
  When `referencedBy` has a key whose `onDelete` (a deleted row) or `onUpdate` (a changed key column) is CASCADE, SET
  NULL or SET DEFAULT, the page says what the server will do to the rows of that table and asks before the Save.
  **A deleted row is compared too** (`deletedOld`, as the cells of `old`): a row another session changed since it was
  read is not deleted with that change. A key whose columns are not `keyColumns` any more stops the Save: its values
  would find another row.
  **A Save whose COMMIT had no answer** (`core/src/doubt.rs`) is not an error like the others: saved again, its new rows
  would be there twice. The driver asks on a new connection whether it is written (PostgreSQL: the status of its
  transaction; MySQL, `core/src/mysql_witness.rs`: some rows of the Save, read right before it and right before its COMMIT;
  when they say no, any one of its other new rows found in the table says that it can not be told, and so does one whose
  key nobody knows: a column of it has its default, or a trigger gave it another value; a new row is looked for
  by its number too (the one the server gave it, or the one that was written: a 0), because another column of its key, the
  state of a job, may have changed since)
  and the answer is the count or a plain error. While the server can not be asked, the error begins with
  **`SAVE_IN_DOUBT `**: the page keeps the changes, lets nobody change them, and the next Save of the same changes
  (`isAgain: true`) asks first; a Save of other changes (the table in another tab) does not end the doubt. When nothing
  can tell (another session changed the row since), the error says so, nothing is written, and it begins with
  `SAVE_IN_DOUBT ` too: the doubt stays until the changes are let go (the rows are read again). An error that begins with
  **`SAVE_PART_WRITTEN `** (a table that can not take changes back) tells that a part of the changes is written: the
  page reads the rows again. The page shows neither of the two words.
- `save_sql` checks the edits as `save_changes` does (a NULL its column can not take, a view, a table with no
  primary key in PostgreSQL: the same error) and writes the statements it would run, between the begin of its
  transaction (`START TRANSACTION`, `BEGIN` with its `lock_timeout`, `BEGIN IMMEDIATE`) and `COMMIT`, with a comment
  at the top. Save sends the values apart from the statements (as parameters); here they are written in, to be read:
  a text in quotes (a quote written twice; in MySQL a text with a backslash or a control character other than a new
  line or a tab as the hex of its UTF-8 bytes, so it means the same in every `sql_mode`), bytes in hex (more than 32
  of them, a file: its first 32 and a comment with its size, `X'89504E47...' /* the first 32 of 2048 bytes */`: a
  file of megabytes would be a text of more megabytes). It runs nothing. `core/tests/sqlite.rs` and `core/tests/postgres.rs` run the text and find the rows Save makes.
- `schema_sql` and `change_schema` write the statement of a change of the structure in Rust
  (`core/src/mysql_schema.rs`): a name is quoted, a type is read word by word against the types the editor knows and
  written again, a text (a default, a comment) is quoted for the `sql_mode` of the session (`NO_BACKSLASH_ESCAPES`
  or not); nothing the person writes goes into the statement as it is. The page shows `schema_sql` before the person
  presses the button. A column changed with `changeColumn` is written whole, so its definition must be the one the
  structure gave (with its collation): `core/tests/schema.rs` writes every column of the sample tables again and
  proves the table does not change. `change_schema` runs in a **strict** `sql_mode`: a change of a type that would
  cut a value or turn it into another one fails, and the data stays as it was (`core/tests/strict.rs`). The server
  changes some values with no error even then (`12.345` in a `DECIMAL(8,2)`, a time in a `DATE`, the spaces at the end
  of a text in a `CHAR`), so **a new type that may lose something is tried first** (`core/src/mysql_type.rs`): the same
  `ALTER TABLE` turns a temporary copy of the values into the new type and back, and one that does not come back the same
  (or is another value in the new type) stops the change. A text that is the same number (`12.5` in a `DECIMAL(8,2)`) is taken, `0012` in a number is not. A text
  that becomes a `JSON` keeps its numbers and its keys: every row is read, and a number a `DOUBLE` would change
  (`123456789.123456789`, not `3.141592653589793`) or a key written twice in an object (MySQL keeps one of its values)
  stops the change (MariaDB keeps a JSON as its text). The table is locked from the check to the
  change (`LOCK TABLES`, when the user may). A default its type would round (`DEFAULT 12.345` in a `DECIMAL(8,2)`) is
  refused in the statement the dialog shows; the dialog runs only the change of the statement it shows. A default of a
  column of bytes is written as `0x41`. A comment with a letter of 4 bytes (an emoji) is refused: MySQL would keep `?`.
  A column whose default or `ENUM` values the server shows as another text than it keeps (`?` for an emoji, a `FLOAT`
  with 6 digits) is locked (`lockedReason`): written again, it would be changed.
  **A change that would break something without a word is refused** (`core/src/uses.rs`): a new name or the drop of a column
  (MySQL and PostgreSQL: a new name of a table too) that a view or a trigger names, in PostgreSQL the function of a trigger;
  the triggers of every table are read, word by word (`core/src/trigger_text.rs`: a table under another name, `INTO` left
  out, a partition by its own name, the transition tables of PostgreSQL). A new column or the drop of one too, when a trigger
  takes or writes whole rows of the table (`INSERT INTO log VALUES (...)`, `SELECT *`, `NEW.*`), and the drop of a table the
  trigger of another one needs (a view of it stays, broken: no data is lost, and MySQL and SQLite let it). A name is looked
  up in its place: the list of an INSERT is of its table, `status` may be a table here and a column there, `to_jsonb(NEW.*)`
  is one value, `to_jsonb(NEW)->>'size'` names a column, and `date(...)`, `INTERVAL 1 DAY` or `::date` does not. `core/tests/trigger_judge.rs` asks the server whether each
  answer was right. MySQL shows no
  trigger of a table another session holds: one that can not name the table is not waited for, one that may is, for 5 s.
  SQLite writes a new name into its triggers, but lets a column go that one of them fills, and a table a trigger or a foreign
  key of another table needs: there the change is made, a write into every table is tried, and the change is taken back when
  one stopped that worked before (a virtual table of a module this SQLite does not have is left out); a column a trigger
  names is not dropped either when another table's column would answer in its place. MariaDB before 11.2 keeps the names a
  `SELECT *` of a trigger had at its first run, so a column of that table keeps its name there too. Not read: a routine a
  trigger calls.
  PostgreSQL drops a key, a `CHECK` or an index with any one of its columns, so a column of one that has other columns too
  is not dropped before it.
- **A new database, and the drop of one** (`core/src/databases.rs`; PostgreSQL: a schema of the database of the
  connection; SQLite refuses both: its database is a file, which Ozden DB never deletes). A new database of MySQL is
  `utf8mb4` whatever the default of the server is. `change_database` refuses to drop a database of the server itself,
  the one the connection opens with, and one that foreign keys of other databases point at. `DROP SCHEMA ... CASCADE` of PostgreSQL
  would take a view, a foreign key or a column of another schema with it: what stands outside is read before and after the
  drop in one transaction, and the drop is taken back when something there is gone (`core/src/pg_databases.rs`). The
  rows of `database_content` are counted for 5 s at most, and to 5 000 000 a table (`hasMoreRows`: there are more).
- **A database as a file** (`export_database`, `core/src/dump.rs`; `mysql_dump.rs`, `pg_dump.rs`, `sqlite_dump.rs`). A
  work may take minutes, so the page gives it a key of its own, `work`: `work_progress` and `stop_work` find it by that.
  - **Everything in the file is of one moment**: a transaction with a consistent snapshot (MySQL), `REPEATABLE READ READ
    ONLY` (PostgreSQL), one read transaction (SQLite). A MySQL table whose engine has no transactions is said in `notes`.
  - **The file is SQL the client of the server runs too** (`mysql`, `psql`, `sqlite3`), and each statement stands under a
    line of Ozden DB: `-- [part bytes rows?] name`. The first lines say the kind of the database, what the file holds and
    where it comes from; the last one counts the tables and the rows and holds the SHA-256 of the file. An import runs
    only what stands under such a line.
  - **Nothing in it names the database**, so it goes into one of another name; a function, a view or a trigger whose text
    names it is said in `notes`.
  - **The order**: PostgreSQL: the types, functions, sequences, tables and views by what needs what (`pg_depend`), the
    rows, then the keys, indexes, triggers and policies; SQLite: the tables, the rows, then the indexes, views and
    triggers; MySQL: the tables with their keys (the file turns `foreign_key_checks` off), the rows, the functions, views,
    triggers and events. A trigger is made after the rows, so it does not run for them.
  - **A value the file can not carry as it is is counted and said in `notes`** (`mysql_kept.rs`): a stored column that was
    worked out in another time zone, a JSON of MySQL with an exact decimal, a date or bytes in it. The default of a
    `FLOAT`, which MySQL shows with 6 digits, is read exactly.
  - **The partitions of a table** of PostgreSQL come with it, also the ones that stand in another schema (made in the
    schema of the file, and said), each with its own defaults. A parent of an old inheritance has only its own rows.
  - **What is not in it is in `notes`**, a sentence each: users and permissions always; a broken view; a thing that needs a
    table that was not chosen; the virtual tables of SQLite (a copy of the file has them); an aggregate, an operator or a
    policy that names a role in PostgreSQL. MySQL: the `DEFINER` is left out (the one who reads the file in is the
    definer), and an event is written switched off.
  - **Only the rows** (`"rows"`): the tables they need first, for tables that are there already.
  - The databases of a MySQL server itself are refused. `core/tests/dump/` runs the file of each kind into a new database
    and writes that one again: the two files are the same.
- **The file read back** (`import_database`, `import_to_sqlite_file`; `core/src/restore.rs`, `mysql_restore.rs`,
  `pg_restore.rs`, `sqlite_restore.rs`).
  - **Nothing that is there is written over.** A file with the structure makes a new database (its name must be free: the
    server says it, not a question before), with the character set of the file; a SQLite one makes a new file, which gets
    its name only when it is whole. An error, or a Stop, leaves nothing: MySQL drops the new database again (it ends a
    transaction at each `CREATE`), PostgreSQL has all of it in one transaction.
  - **The file is read whole before the first statement runs**: a file that is cut, changed (its SHA-256), of another kind
    or of another program is refused, and so is a statement an export does not write (`PartRule`: how a statement of each
    part begins; one statement under each line). This keeps from a mistake, not from a file made to harm: its functions and
    triggers run with the rights of the connection.
  - **Only the rows** go into tables that are there, in one transaction, only into columns of the same names and the same
    types (the file has them, in the parts `columns`): a server would round or cut a value for a narrower column without an
    error. The rows a part says are counted against the ones the server wrote (a trigger or a rule may leave one out).
    The triggers of the tables run, and `notes` names them. The keys are checked: MySQL checks a key of a circle, or of a
    table that points at itself, with a query after the rows; PostgreSQL takes the rows of a table that points at itself in
    one statement (from a temporary table), and the next numbers of its sequences come after the new rows.
  - The extensions a PostgreSQL file needs are asked for, not made (they are of the whole database).
  - What can not be taken back is said: a trigger that writes into a MyISAM table keeps its rows after an error or a Stop,
    and an import whose last COMMIT had no answer says that its rows may be there. A rule `INSTEAD` on a table of
    PostgreSQL refuses the import of only the rows (it would take them somewhere else).
  - `core/tests/dump/restore.rs`, and the path `database_file` of `core/tests/round_trip/`: every type.
- `copy_database` copies a SQLite file page by page with the backup of SQLite (a program that writes meanwhile is not
  stopped). It refuses a target with a log beside it (`-wal`, `-journal`): SQLite would read that log into the copy. Both
  commands write into a file of its own name beside it (`<path>.<number>.part`, `core/src/new_file.rs`: a file that is
  there is never taken) and move it at the end, and refuse the file of the open database itself.
- A change of the structure and the drop of a database wait 5 s for a table another session uses (an SQL tab with a transaction
  left open is enough), then say so: the wait of MySQL itself is a year.
- `run_query` runs the statements of `sql` one after the other in `database` (`""`: the default of the connection).
  An error of a statement does not reject the promise: it is `error` of the answer, after the results before it (an
  `INSERT` before a failed `SELECT` was done). Only an error before the first statement rejects it (a lost
  connection, a database that is not there).
  It runs with `sql_safe_updates = 1`: an `UPDATE` or a `DELETE` with no key column in its `WHERE` and no `LIMIT`
  stops before it runs (`Error 1175`). When it is the one statement of the run, `everyRow` is true: the page asks
  the person, and a yes runs it again with `allowEveryRow: true` (a comment after its `;` is no statement of its
  own). After another statement it is not asked about: the error tells to run it alone. The statements are sent
  one by one, as the `mysql` client sends them (`mysql_sql.rs`): `DELIMITER //` changes the end of a statement (its
  line is never sent), a `;` in the body of a routine written without it (`CREATE PROCEDURE ... BEGIN ...; END`,
  MariaDB's `BEGIN NOT ATOMIC`) does not end it, and a backslash in a text is read in the `sql_mode` the session
  has at that statement. A Stop marks the run and kills its statement (`KILL QUERY`); the next one is not sent, so
  a `SLEEP()` that ends with no error stops the run too ("The query was stopped: the statements after it were not
  run."). The price: a round trip a statement (an SQL file of 1,000 `INSERT`s over a slow tunnel takes longer).
  **An SQL tab has a session of its own** (`session`: its key, `"query-1"`...): a connection opened on its first
  run, not from the pool, kept until the tab closes (`close_query_session`) or the connection closes. A transaction
  a run leaves open (`START TRANSACTION`, or `autocommit = 0`) stays open for the next run (`inTransaction`), so
  `START TRANSACTION` and `COMMIT` can be in two runs; a `SET` or a temporary table stays too. Its changes are seen
  only in that session until `COMMIT`. The page shows it, offers Commit and Roll back (one at a time: a second press would
  commit what the next run began; Stop reaches a COMMIT that waits for another session, and a tab closed meanwhile waits for
  its answer), and asks before the tab, the connection or the window closes, also while a script runs: it may have opened a
  transaction, which is told only with its answer. What nobody knows yet (a COMMIT on its way, a Save whose answer was lost)
  is said apart from what the other tabs lose (`confirmLeave` of `app.js`);
  whatever ends a session takes a transaction still open back, never commits it
  (on a lost connection the server does the same). A session the server closed (`wait_timeout`, a `KILL`, the network)
  is opened again by the next run, and that is always said once. When no transaction was open the run goes on in the
  new session and its `sessionNote` says that the `SET`s, the variables and the temporary tables of the old one are
  gone. When one was, the run runs nothing and its `error` says the transaction is lost (`core/tests/sessions.rs`);
  the same when the session had its `autocommit` off with nothing changed yet: the new session would save each
  statement at once. The loss is kept until a run has said it: also when the new connection does not open at the first
  try (the network comes back late), and after the question of `everyRow` (the run after the yes says it again).
  A run with no session (`session` `""`: the window check) takes a connection of the pool: a transaction it leaves
  open is taken back, and `notice` says so.
- `export_table` writes every row of the condition of `request`, in its order (its `offset` and `limit` are not
  used), to the file at `path` (chosen by the person in the save dialog of `Backend.chooseSaveFile`). `format`:
  `"csv"` (the UTF-8 mark for Excel, a header row, NULL an empty cell and an empty text `""`, bytes `0x...`), `"sql"`
  (`INSERT` statements of 100 rows, the escapes of mysqldump, bytes `X'...'`) or `"sqlWithStructure"` (the same, with
  the statements that make the table before its rows: its `CREATE TABLE` and its indexes, a comment naming the
  tables its foreign keys point at; no `DROP TABLE`; the triggers of a SQLite table after its rows, so they do not
  run for the rows read back in; a view is refused). An SQL file of a table leaves the generated columns out: the
  server works them out again and refuses a value for them (a CSV file has them). The rows are streamed: a table of
  millions of rows is not held in memory. The file is written under a name no other file has and moved at the end
  (`core/src/new_file.rs`), so an export cut in the middle leaves no half file.
  An SQL file of MySQL sets the `sql_mode` of its session without `NO_BACKSLASH_ESCAPES` and with
  `NO_AUTO_VALUE_ON_ZERO`, and `time_zone` `'+00:00'` (its `TIMESTAMP`s are written in UTC), as mysqldump, and gives both
  back at its end: it puts the same texts, the same 0 of an `AUTO_INCREMENT` column and the same moments back in any
  session and on another server. Each `TIMESTAMP` is turned into UTC by the server, value by value
  (`core/src/mysql_moments.rs`); the session keeps its own zone, so the condition and the dates of a query mean the same as
  on the screen. A CSV keeps the time zone of its session (the one the grid shows). A plain `FLOAT`
  of MySQL is read as a `DOUBLE` and written with the shortest digits of the same FLOAT (`16777216`, `1.2345679`; the
  text protocol gives `16777200`, `1.23457`): in the grid (`table_page`) and in the file; a result of the SQL tab with a
  `FLOAT` is read in the binary protocol for it (`core/src/mysql_exact.rs`).
- `export_query` runs `sql` again, all its rows, not only the 1000 a run keeps. It must be **one statement that reads**
  (`SELECT`, `WITH`, `SHOW`, `DESCRIBE`, `EXPLAIN`, `TABLE`, `VALUES`), and it runs in a read-only transaction, so it
  can not change data (`"sqlWithStructure"` is refused: a result has no table of its own). It runs in the session of
  the tab (`session`): a query that uses its variables, its `SET`s or its temporary tables would give other rows
  elsewhere, and the file must have the rows of the screen. With a transaction open there it is refused (the one of
  the export would end it), and a lost session is an error, not an empty file. A Run of the tab is not started until
  its file is written (the page says so). `""`: a connection of its own.
- `import_csv` reads the file row by row (`core/src/import.rs`, RFC 4180: an empty value without quotes is NULL, `""`
  an empty text, a value of a binary column `0x...` its bytes, as `export_table` writes them; only UTF-8 text; a blank
  line is skipped, but in a file of one column it is a row: a NULL) and
  writes its rows with `INSERT` statements of 500 rows, **all in one transaction and in a strict `sql_mode`**: a
  value the column can not take stops it, nothing is written, and the error names the line of the file. SQLite and
  PostgreSQL: a row the table leaves out without an error (`ON CONFLICT IGNORE`, a trigger) stops it too. A table that
  can not take changes back (MyISAM) gets one row a statement, and the error says how many rows stay written (the
  page says so before); one whose triggers write into such a table (`keptByTriggers`) says what stays there. Not
  `LOAD DATA LOCAL`: it is off in MySQL 8 and it can not refuse a value.
  **A value a Save would refuse stops it too** (`core/src/written.rs`, above), with the number of its line: the server
  writes `12.345` into a `DECIMAL(8,2)` as `12.35` with no error. A `bytea` takes the `\x41` of psql too.
  MySQL: the
  session adds `NO_AUTO_VALUE_ON_ZERO`, so a 0 of the file in an `AUTO_INCREMENT` column stays 0 (an empty value
  still gets the next number). SQLite writes with `INSERT OR ABORT` (Save too: `UPDATE OR ABORT`): a
  `UNIQUE ON CONFLICT REPLACE` would delete the row of the same value, and the rows that point at it.
  `core/tests/import.rs` exports tables and imports them again: their checksums are the same.
- `cancel_query` sends `KILL QUERY` on a second connection, for the query of that session (the open transaction of
  the session stays open); SQLite interrupts the statement of that session (`sqlite3_interrupt`) and the ones after it
  (a progress handler: an interrupt between two statements would stop nothing); PostgreSQL sends the
  cancel key of the connection of that session. Both stop only a statement that runs, so a cancel goes out again every
  100 ms while the query is still there (3 s at most), and the answer comes after it ended. A page of a table is stopped the same way by its `cancelKey`: a
  newer page of the tab, its Stop and a closed tab stop the one still read (`TableTab.stopQuery`); the Stop of a page
  is also a mark its next statement looks at (MySQL and PostgreSQL: a cancel between its rows and their count would
  find nothing running). A run has the same mark from its start: while its lost connection is opened again (the
  answer is `true`, the run ends before its first statement) and while PostgreSQL asks the plan of an `UPDATE`, which
  may wait for a lock. **Its `false` is normal**: a Stop pressed right after Run can come before the run began. The
  page asks again every 100 ms until the run ends (`QueryTab.stop` in `ui/query-tab.js`). The stopped query answers
  with its error ("Query execution was interrupted", "The query was stopped.").

### SQLite (`core/src/sqlite.rs`, `sqlite_plan.rs`, `sqlite_save.rs`, `sqlite_schema.rs`)

The same commands and shapes; what is not the same as MySQL:

- **The file**: `open_connection` opens the file of the connection, never makes one (a missing file is an error, so a
  typo does not leave an empty database); a new file is `new_sqlite_file`. `PRAGMA foreign_keys = ON`, and 5 s of
  waiting for a file another program writes. A file may come from anybody (a double-click on a file of a mail):
  `SQLITE_DBCONFIG_TRUSTED_SCHEMA` off (a view, a trigger, a default may use only the functions that change nothing)
  and `SQLITE_DBCONFIG_DEFENSIVE` on (no `writable_schema`, nothing that writes the file into a broken one).
- **A file opened from the system** (a double-click in Finder or Explorer, Open With; `bundle.fileAssociations` of
  `tauri.conf.json`: `.sqlite`, `.sqlite3`, `.db3`; on macOS `.db` too, as an alternative, `tauri.macos.conf.json`;
  the MSIX offers all four): macOS gives its path as an event of the app, Windows and Linux as an argument of the
  program; a second start gives its arguments to the app that runs (`tauri-plugin-single-instance`, not in the
  window check and not in the snap) and ends. `src-tauri/src/opened_files.rs` keeps the paths until the page takes them
  (`take_opened_files`, at its start and on the event `files-opened`); the page opens the last one: the saved
  connection of the same file, else a new one named after the file. The library is in the app (rusqlite, `bundled`): nothing to install.
- **The tree** has one database, `main` (the file), and the page opens it. A database an `ATTACH` of the SQL tab
  adds is not in the tree.
- **The values**: an integer and a text are sent as they are; a real number as its shortest exact text (`0.1`,
  `1e20`); a blob and a text that is not UTF-8 as bytes. A value the page sends to a column of texts (`TEXT`,
  `VARCHAR`...: the affinity TEXT) is stored letter by letter: as a number, SQLite would write `1e20` there as
  `1.0e+20`. In another column it is stored as a number when the text is one and comes back the same, else as a text
  (the column's type affinity does the rest, as in SQLite itself). The text `'5'` beside the number `5` in a column
  without a type: the page shows both as `5`; a copy of the text (`numberTexts`, the copy of one cell) is pasted and
  saved as a text (`isText`), a typed `5` is a number.
- **A table with no primary key** is changed by its `rowid`: `info.key` is `["rowid"]` and the grid shows it as a
  column (its name is `_rowid_` or `oid` when a column has the name `rowid`). A `WITHOUT ROWID` table always has a key.
  **A table whose key keeps every value as it is given** (a key with no type, `BLOB` or `ANY`) is changed by its
  `rowid` too: the page has only `"5"` for `5` and for `'5'`, so such a key could find another row. Its files have no
  `rowid`. In a `WITHOUT ROWID` table it is still found by its key.
- **A Save** is one `BEGIN IMMEDIATE` transaction; each statement must change exactly one row (`<>` 1: nothing is
  saved). A key of texts finds its row by its letters. The `old` check compares the value and its text (a column of
  texts: only the text; `IS` in a binary collation), so a `COLLATE NOCASE` column still sees a change of case.
- **`run_query`** has no `sql_safe_updates`: Rust asks SQLite how it will run an `UPDATE` or a `DELETE`
  (`EXPLAIN QUERY PLAN`); when it would read every row of the table it changes (no `SEARCH` of that table: one of
  another table of an `UPDATE ... FROM` does not count, `core/src/sqlite_plan.rs`), it stops before it runs with
  `everyRow`, as MySQL's `Error 1175` does. A session is a connection of its own to the file, as in MySQL.
- **The structure**: `addColumn` only at the end (`after: null`), not an auto column; `changeColumn` changes only the
  name (SQLite can not change a type, NULL or a default without a new table: the dialog says to write it in the SQL
  tab); `createTable` makes `"id" INTEGER PRIMARY KEY` (its rowid). `dropTable` is refused while rows of another
  table point at its rows with an `ON DELETE` that would delete or change them (`DROP TABLE` deletes its rows first),
  and while no row could be added to a table that points at it or whose trigger writes into it (`uses.rs`, above);
  `dropIndex` of the unique index a foreign key finds its rows by is refused (every write of that table would fail
  with "foreign key mismatch"), unless another one serves the key: not partial, and with the collation of each column
  (a `COLLATE NOCASE` one does not serve a `BINARY` column). `createSql` is the `CREATE` statements of the
  table and its indexes and triggers, as SQLite keeps them. `engine` is `""` and `isTransactional` true.
- **An export as SQL** writes each value with the type SQLite keeps it in, whatever the type of its column: a text in
  a `BLOB` column stays a text, `'5'` and `5` of a column without a type stay apart. The texts are as SQLite reads
  them (no `SET NAMES`, `''` for a quote, a text with a NUL or not UTF-8 as `CAST(X'..' AS TEXT)`), an infinite number
  is `1e999`.
- **An export as CSV** has only the text of each value: an import of it gives `'5'` back as `5` and bytes in a column
  of texts back as a text. Each value is read as the import would read it while the file is written; the columns
  where a value would get another type are `retyped`, and the page says so after the file (an SQL file keeps them).

### PostgreSQL (`core/src/postgres.rs`, `pg_save.rs`, `pg_schema.rs`, `pg_sql.rs`)

The same commands and shapes; what is not the same as MySQL:

- **One database a connection** (`database` of the connection, `postgres` when it is empty; another database is
  another connection). **The tree shows its schemas where MySQL shows databases**, without `pg_*` and
  `information_schema`, so the `database` of every command is a schema here; the page opens `public`. A table is a
  table, a partitioned or a foreign table (the parts of a partitioned table are not listed); a view is a view or a
  materialized view. TLS: `useTls` asks for it (`sslmode=require`, the certificates of webpki-roots, the name of the
  host also through an SSH tunnel); without it the connection is plain. The driver is tokio-postgres (pure Rust).
- **The values**: a page casts every column to `text` and the SQL tab uses the simple query, so every value is the
  text the server writes (`12.50`, `{a,"b c"}`, `{"a": 1}`, `t`); a `bytea` comes as bytes. A value the page sends
  goes as a text parameter too: the server reads it as a literal of the type of its column.
- **The condition** of a page runs through the extended protocol (one statement only), and `;` outside a text, a name,
  a `$$` text or a comment is refused before it is sent.
- **A table with no primary key** is only read (a row has no stable address: `ctid` changes when it is updated).
- **A Save** is one transaction that waits 10 s at most for a row another session holds (`lock_timeout`: then
  nothing is saved, and the error says why); each statement must change exactly one row. The `old` check compares the
  text of the cell (`"c"::text COLLATE "C" IS NOT DISTINCT FROM $n`), so a change of a number, a json or an array is
  seen, and one of case in a collation that takes `a` for `A`.
- **`run_query`** has no `sql_safe_updates`: before an `UPDATE`, a `DELETE` or a `WITH` runs (or one of them after
  `EXPLAIN ANALYZE`, which runs it), Rust asks the plan of the
  server (`EXPLAIN (FORMAT JSON)` with `enable_seqscan` off, in a transaction or a savepoint taken back: it runs
  nothing); a scan of the whole table it changes stops it with `everyRow`. The statements are split in Rust
  (`pg_sql.rs`) as PostgreSQL and psql read them: a comment in another one, a line comment that ends at a `\r`, a
  `;` in parentheses or in the body of a function of SQL (`BEGIN ATOMIC ...; END`) ends nothing. A session is a connection of its own; a
  transaction left open by a run without a session is taken back, as in MySQL. **A COMMIT of a transaction an error
  stopped is a ROLLBACK** that PostgreSQL answers without an error: `notice` says that nothing was saved, and the run
  ends there (the statements after it count on the changes). The `NOTICE`s and `WARNING`s of a
  statement are its `warnings`. Each run starts with `SET search_path TO "schema", public`.
- **The structure**: the columns, the indexes (`PRIMARY` for the primary key, `index_type` the access method, `BTREE`,
  `GIN`...), the foreign keys of both sides (also of other schemas), and `createSql` written from the catalog (the
  columns, the constraints, the other indexes, the comments, the partitions at every level with the constraints and
  indexes of their own; a view as `pg_get_viewdef`). `engine` is `""` and
  `isTransactional` true.
- **The changes of the structure** run in one transaction, all their statements or none, waiting 5 s at most for a
  table another session uses. `addColumn` only at the end; `changeColumn` writes only what changed (the type with
  `USING "c"::type`, NULL, the default, the identity, the name, the comment); **a new type is checked first**: the
  values that would not come back the same through it (a text cut, a number rounded) stop the change, with their
  count and one of them. A text that is the same number is taken (`10` in a `numeric(10,2)` is `10.00`), `0012` is
  not, as in MySQL. Texts are compared `COLLATE "C"`: a collation that is not deterministic takes `AB-` for `AB`. A
  default its new type would round is refused (PostgreSQL keeps `12.345` and rounds it into each new row), and so is
  one that does not fit its type (`varchar(5) DEFAULT 'ABCDEFGHIJ'`: PostgreSQL takes it, then each new row without a
  value there fails); a new table and a new column are checked the same way. An auto
  increment is an identity column (`GENERATED BY DEFAULT AS IDENTITY`; a serial is read as one too); a new one starts
  after the greatest value. `dropIndex` of a unique constraint drops the
  constraint; `createTable` makes `"id" integer GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY`. A default that is not
  a value, NULL or the time of now (`gen_random_uuid()`) locks the column for the dialog. A name is 63 bytes at most.
- **An export as SQL** writes `SET client_encoding = 'UTF8'`, a quote twice, `E'...'` for a text with a backslash
  (the same with any `standard_conforming_strings`), bytes as `decode('..', 'hex')`. The rows of a table with a
  `GENERATED ALWAYS AS IDENTITY` column are `INSERT ... OVERRIDING SYSTEM VALUE`. `"sqlWithStructure"` makes the
  sequence of a serial column before its table, and sets the next number of every serial and identity column after the
  rows (`setval`); `"sql"` does not: its rows go into a table that is there, and whose numbers may be further on. An
  export runs in a
  `READ ONLY` transaction through a cursor, so a long result is never held in memory. The transaction sets
  `DateStyle` `ISO`, `IntervalStyle` `postgres`, `bytea_output` `hex` and `extra_float_digits` `3` for itself
  (`SET LOCAL`): a `SET` of the tab, the database or the role (`'SQL, DMY'` writes 3 April as `03/04/2026`) does not
  change the file. A result reads a `bytea` the server writes as escapes (`bytea_output = escape`) as its bytes too.

### The query history

| Command | Arguments | Answer |
|---|---|---|
| `list_history` | `connectionId` | `[HistoryItem]`, the newest first |
| `add_history` | `connectionId`, `database`, `sql` | `false` when it is not kept (empty, or it may hold a password) |
| `clear_history` | `connectionId` | `null` |

- `history.json` in the folder of the settings, next to `connections.json`: the last 300 queries of all the
  connections. A query run again moves to the top.
- **A query that may hold a password is never written** (the words `IDENTIFIED` or `PASSWORD`: `CREATE USER ...
  IDENTIFIED BY`, `SET PASSWORD`).

### The open tabs

| Command | Arguments | Answer |
|---|---|---|
| `load_tabs` | `connectionId` | `SavedTabs`: the tabs of the connection when it was closed (`tabs: []` the first time) |
| `save_tabs` | `connectionId`, `saved: SavedTabs` | `[{ place, reason }]`: the SQL tabs whose text is not written (`"password"`, `"long"`, `"many"`) |

```text
SavedTabs       { tabs: [{ id, kind: "table" | "query", database, table, filter, sql, isLink, widths }], active }
                  id: made by the page at the first write of the tab and kept with it ("": a file of v0.4.5)
                  filter: the condition of a table; sql: the text of an SQL tab; active: the place of the shown tab
                  widths: the widths a drag gave to the columns of a table, { name: px } ({}: none)
```

- `tabs.json` in the folder of the settings: the tabs of each connection, written when they change (the page waits
  for the changes to rest) and when the connection or the window closes; they come back when it opens again. A tab whose text may
  hold a password (the rule of the history, on the condition too) is not written, nor an SQL text over 200 000
  bytes, nor more than 40 tabs: the page says which SQL tab it is before the connection or the window closes. Deleting a
  connection deletes its tabs.
- A `tabs.json` that can not be read is an error, never "no tabs": nothing is written over it, and the page writes no list
  for a connection whose saved tabs it could not read. One with a broken text is put aside as `tabs-not-read-<time>.json`.
- Two windows of one connection (in the snap a second start is an app of its own): `save_tabs` writes the tabs of its
  window, then the ones the other window wrote since this one loaded or saved them (a tab it does not have, also one
  with the same text, or another text of one of its tabs: both texts are kept). A tab is known by its `id` and its
  content: a query pasted into a new tab of another window is a tab of its own. Both lists come back when the
  connection opens again.
- `connections.json`, `history.json` and `tabs.json` are each written under a lock between the apps (`<file>.lock`
  beside it): no app writes back a list without the new item of another.

### Settings

| Command | Arguments | Answer |
|---|---|---|
| `save_preferences` | `preferences: Preferences` | `null`; the zoom of the window changes at once (`openConnection` is not taken from the page) |
| `restart_app` | | nothing: the app ends and starts again, with the theme of Settings (the page asks about its changes and writes its tabs first) |
| `remember_open_connection` | `connectionId` | `null`; the connection open now (`""`: none), opened again at the next start |
| `take_opened_files` | none | `[path]`: the SQLite files opened from the system since the page asked last, the oldest first (a file the app started with too: then the connection of the last start does not open) |

```text
Preferences     { theme: "system" | "light" | "dark" | "nightBlue" | "warmBrown" | "forestGreen" | "deepTeal", zoom, openConnection }   zoom: 1 is 100 % (0.5 to 2; the page offers 1, 1.1, 1.25)
                  openConnection: the id of the connection that was open when the app was closed ("": none)
```

- `preferences.json` in the folder of the settings. The page does not ask for it: Rust makes the window itself
  (`"create": false` in `tauri.conf.json`) and gives it `window.OZDEN_DB_PREFERENCES` before the scripts of the page,
  so the theme is chosen before anything is drawn; a new theme is taken when the app starts again. The window takes
  its look from it too: the parts the system draws are dark in a dark theme (`nightBlue`, `warmBrown`,
  `forestGreen` and `deepTeal` are dark), and on macOS the title bar of these four is in its color (a transparent title bar).
- The size of the text is the zoom of the webview (as the ⌘+ of a browser), not `page.zoom` of basic.js (a CSS
  transform: the places of the mouse would need a fix in every component).

### The dialogs of the system (in the page, through Tauri's dialog plugin)

`Backend.chooseSaveFile(name, format)` (the save dialog of an export), `Backend.chooseCellFile()` and
`Backend.chooseCellSavePath(name)` (a file for a cell of bytes, the file of its value), `Backend.chooseKeyFile()` (the open dialog,
in `~/.ssh`), `Backend.chooseSqliteFile()` (the open dialog of a SQLite file), `Backend.chooseNewSqliteFile(name)` (the
save dialog of a new one, then `new_sqlite_file` or `import_to_sqlite_file`) and `Backend.chooseDatabaseFile()` (the open
dialog of a file of `export_database`). They are not commands of the app: `capabilities/default.json` gives the page only `dialog:allow-save` and
`dialog:allow-open`, not the message or ask dialogs of the plugin.

## Another kind of database

A kind is a struct that implements `Driver` (`core/src/lib.rs`), like `MySqlDriver` in `core/src/mysql.rs`,
`PostgresDriver` in `core/src/postgres.rs` and `SqliteDriver` in `core/src/sqlite.rs` (the parts of the grid they
share are in `core/src/grid.rs`):

1. Write the driver: the quoting of the names, the pages of rows, the names of the types and the stop of a query are
   its own. The page never sees the SQL of a kind.
2. Add its name to `KINDS` and its line to `connect()` in `core/src/lib.rs` (a kind that is a file: `FILE_KINDS`
   too, so no password, host or SSH is asked or kept).
3. Give the page its choice: its line in `ConnectionDialog.KINDS` of `ui/connection-dialog.js` (and `FILE_KINDS`), its
   default port, and the functions of its SQL in `SQL_FUNCTIONS` of `ui/query-tab.js`.
4. Its tests in `core/tests/` with a test server of its own (never the server of the computer); a file needs none
   (`core/tests/sqlite.rs`: a file of the folder of the system for temporary files).
5. Its lock: a read-only connection opens its sessions so that the database itself refuses a write, its runs pass every
   statement through `check_statement()` when they need it, and `core/tests/common/locked.rs` proves it.

The commands, the shapes and the page stay as they are.

## A web version

The core has no window and no Tauri in it, so a web server can call the same functions:

- **The server**: a small Rust web server (Ex: axum) with one route per command, `POST /api/<command>` with the same
  JSON, that calls `ozden_db_core` and keeps the open connections per session (the `OpenConnections` of
  `connections.rs` is the model).
- **The page**: only `Backend.call()` changes, to a `fetch("/api/" + command, ...)` that rejects with the text of an
  error.
- **What is not the same on the web**: the passwords (no store of the system on a server: a session, or a vault of
  the server), who may reach which database (a login of the site), and the security of a server open to a network.
  These are decisions of that version, not of this list.
