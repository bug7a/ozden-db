// Bismillah
//
// bench.rs - Ozden DB v0.4
// WHERE round_trip WORKS: a connection of one kind with tables of its own, and what a table holds read past the app's
// own reading of values: the print of a value is its bytes as the server keeps them (HEX of MySQL, the binary form of
// PostgreSQL, the type and the bytes of a cell of SQLite), so two values that only look the same are not the same.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::types::{mysql_types, postgres_types, sqlite_types, Form, TypeCase, POSTGRES_OWN_TYPES};
use ozden_db_core::{
    connect, create_sqlite_file, import_to_new_sqlite_file, BytesStart, CellEdit, CellRequest,
    CellValue, ConnectionSettings, CsvImport, CsvOptions, DatabaseExport, DatabaseImport, Driver,
    DumpContent, ExportFormat, PageRequest, Progress, QueryRun, RowChange, Secrets, SshTrust,
    TableEdits, TablePage,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

const MYSQL_SERVER: &str = "127.0.0.1:3307";
const MYSQL_DATABASE: &str = "ozden_safety";
const POSTGRES_SERVER: &str = "127.0.0.1:5433";
const POSTGRES_DATABASE: &str = "ozden_test";
const SQLITE_FILE_START: &str = "ozden-db-matrix-";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    MySql,
    Postgres,
    Sqlite,
}

/// What a cell holds: its print (the value itself) and its text as the server writes it (None: NULL)
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub print: String,
    pub text: Option<String>,
}

/// A cell as the grid copies it
pub struct Copied {
    /// Of its row
    pub id: i64,
    /// What a paste of it writes
    pub edit: CellEdit,
    /// What a Save of its own cell says it read
    pub read: CellEdit,
    /// The page does not write it (bytes in a column that takes no file): the app must refuse it too
    pub is_read_only: bool,
}

pub struct Bench {
    pub kind: Kind,
    pub driver: Arc<dyn Driver>,
    /// The database (MySQL), the schema (PostgreSQL) or "main"
    pub place: String,
    path: String,
}

fn settings(kind: Kind, file: String) -> ConnectionSettings {
    let (name, variable, server, user, database) = match kind {
        Kind::MySql => ("mysql", "OZDEN_DB_TEST_MYSQL", MYSQL_SERVER, "root", ""),
        Kind::Postgres => (
            "postgres",
            "OZDEN_DB_TEST_POSTGRES",
            POSTGRES_SERVER,
            "postgres",
            POSTGRES_DATABASE,
        ),
        Kind::Sqlite => ("sqlite", "", ":0", "", ""),
    };
    let server = std::env::var(variable).unwrap_or_else(|_| server.to_string());
    let (host, port) = server.split_once(':').expect("host:port");
    ConnectionSettings {
        kind: name.to_string(),
        host: host.to_string(),
        port: port.parse().expect("a port number"),
        user: user.to_string(),
        file,
        database: database.to_string(),
        use_tls: false,
        ssh: None,
        read_only: false,
    }
}

async fn open(settings: &ConnectionSettings) -> Arc<dyn Driver> {
    match connect(settings, &Secrets::default(), &SshTrust::default()).await {
        Ok(driver) => Arc::from(driver),
        Err(error) => panic!(
            "The {} test server does not answer ({error}). Start it: ./tools/test-mysql.sh start, \
             ./tools/test-postgres.sh start",
            settings.kind
        ),
    }
}

impl Bench {
    /// A bench for one path of the test: the names of its tables begin with path
    pub async fn open(kind: Kind, path: &str) -> Bench {
        match kind {
            Kind::MySql => {
                let driver = open(&settings(kind, String::new())).await;
                let bench = Bench {
                    kind,
                    driver,
                    place: MYSQL_DATABASE.to_string(),
                    path: path.to_string(),
                };
                let make = format!("CREATE DATABASE IF NOT EXISTS {MYSQL_DATABASE}");
                bench.driver.run_query("", &make, false).await.unwrap();
                bench
            }
            Kind::Postgres => {
                let mut server = settings(kind, String::new());
                server.database = "postgres".to_string();
                let driver = open(&server).await;
                // WHY its error is not looked at: the database is there already, or the next line says it is not
                let make = format!("CREATE DATABASE {POSTGRES_DATABASE}");
                driver.run_query("", &make, false).await.unwrap();
                driver.close().await;
                let bench = Bench {
                    kind,
                    driver: open(&settings(kind, String::new())).await,
                    place: format!("matrix_{path}"),
                    path: path.to_string(),
                };
                let place = &bench.place;
                let make = format!(
                    "DROP SCHEMA IF EXISTS {place} CASCADE; CREATE SCHEMA {place}; {POSTGRES_OWN_TYPES}"
                );
                let run = bench.driver.run_query(place, &make, true).await.unwrap();
                // WHY a second time: the schema was not there when the run began, so it was not the one searched
                if run.error.is_some() {
                    bench.run(path, &make).await;
                }
                bench
            }
            Kind::Sqlite => {
                let file = std::env::temp_dir().join(format!("{SQLITE_FILE_START}{path}.sqlite"));
                let _ = std::fs::remove_file(&file);
                let file = file.to_string_lossy().to_string();
                create_sqlite_file(&file).expect("a new file");
                Bench {
                    kind,
                    driver: open(&settings(kind, file)).await,
                    place: "main".to_string(),
                    path: path.to_string(),
                }
            }
        }
    }

    pub fn types(&self) -> Vec<TypeCase> {
        match self.kind {
            Kind::MySql => mysql_types(self.driver.server_version().contains("MariaDB")),
            Kind::Postgres => postgres_types(),
            Kind::Sqlite => sqlite_types(),
        }
    }

    pub fn table(&self, number: usize) -> String {
        format!("matrix_{}_{number}", self.path)
    }

    /// Runs sql as a new SQL tab would, with the settings the server gives to everybody; its error is the result
    pub async fn run_as_new(&self, sql: &str) -> Result<(), String> {
        let run = self.driver.run_query(&self.place, sql, true).await?;
        run.error.map_or(Ok(()), Err)
    }

    /// Runs sql of the test itself, for a table
    // WHY a session: it keeps one connection, and a connection for each statement would use up the ports of the
    // computer. WHY one for each table: the types are checked at the same time
    async fn query(&self, table: &str, sql: &str) -> Result<QueryRun, String> {
        let run = self
            .driver
            .run_in_session(table, &self.place, sql, true)
            .await?;
        match run.error {
            Some(error) => Err(error),
            None => Ok(run),
        }
    }

    pub async fn try_run(&self, table: &str, sql: &str) -> Result<(), String> {
        self.query(table, sql).await.map(|_| ())
    }

    pub async fn run(&self, table: &str, sql: &str) {
        if let Err(error) = self.try_run(table, sql).await {
            panic!("{:?}: {error}\n{sql}", self.kind);
        }
    }

    /// A new table (id, v) with v of the type; v is the key when is_key. Err: the type can not be one
    pub async fn make_table(
        &self,
        table: &str,
        case: &TypeCase,
        is_key: bool,
    ) -> Result<(), String> {
        let columns = match is_key {
            true => format!("v {} NOT NULL PRIMARY KEY, id BIGINT", case.sql),
            false => format!("id BIGINT NOT NULL PRIMARY KEY, v {} NULL", case.sql),
        };
        let columns = match self.kind {
            Kind::Sqlite => columns.replace("BIGINT", "INTEGER").replace(" NULL", ""),
            _ => columns,
        };
        let columns = columns.replace(" NOT PRIMARY", " NOT NULL PRIMARY");
        self.run(table, &format!("DROP TABLE IF EXISTS {table}"))
            .await;
        self.try_run(
            table,
            &format!("CREATE TABLE {table} ({columns}) {}", case.suffix),
        )
        .await
    }

    /// Writes the values of the type, from id 1, and a NULL after them; a value the column does not take is left out
    // WHY no strict sql_mode: a zero date is a value old tables have
    pub async fn fill(&self, table: &str, case: &TypeCase, with_null: bool) {
        for (place, value) in case.values.iter().enumerate() {
            let id = place + 1;
            let insert = format!("INSERT INTO {table} (id, v) VALUES ({id}, {value})");
            let insert = match self.kind {
                Kind::MySql => format!("SET SESSION sql_mode = ''; {insert}"),
                _ => insert,
            };
            let written = self.try_run(table, &insert).await;
            let may_fail = self.kind == Kind::Sqlite || !with_null;
            assert!(
                may_fail || written.is_ok(),
                "{} {value}: {written:?}",
                case.sql
            );
        }
        if with_null {
            let id = case.values.len() + 1;
            self.run(
                table,
                &format!("INSERT INTO {table} (id, v) VALUES ({id}, NULL)"),
            )
            .await;
        }
    }

    /// A value itself, as an expression of SQL that gives its bytes
    fn print_sql(&self, case: &TypeCase) -> String {
        let value = match (self.kind, case.form) {
            // WHY no CAST and no COALESCE: both write a DOUBLE with fewer digits than it has
            (Kind::MySql, Form::Single | Form::Double) => return "v * 1E0".to_string(),
            (Kind::MySql, Form::Bits) => "HEX(v + 0)",
            (Kind::MySql, Form::Json) => "CONCAT(JSON_TYPE(v), ' ', HEX(CAST(v AS CHAR)))",
            // WHY both: a zero TIMESTAMP and one out of its hours look the same in one of them
            (Kind::MySql, Form::DateTime) => "CONCAT(CAST(v AS CHAR), ' ', UNIX_TIMESTAMP(v))",
            (Kind::MySql, Form::Choice) => "CONCAT(v + 0, ' ', HEX(v))",
            (Kind::MySql, Form::Number) => "CAST(v AS CHAR)",
            (Kind::MySql, _) => "HEX(v)",
            (Kind::Postgres, _) => "encode(record_send(ROW(v)), 'hex')",
            (Kind::Sqlite, _) => {
                "typeof(v) || ' ' || CASE typeof(v) WHEN 'real' THEN printf('%!.17g', v) ELSE hex(v) END"
            }
        };
        format!("COALESCE({value}, 'NULL')")
    }

    /// A value as a text, written by the server
    fn text_sql(&self, case: &TypeCase) -> &'static str {
        match (self.kind, case.form) {
            (Kind::MySql, Form::Single | Form::Double) => "v * 1E0",
            (Kind::MySql, Form::Bits) => "CAST(v + 0 AS CHAR)",
            (Kind::MySql, Form::Bytes | Form::Shape) => "CONCAT('0x', HEX(v))",
            (Kind::MySql, _) => "CAST(v AS CHAR)",
            (Kind::Postgres, Form::Bytea) => "'0x' || encode(v, 'hex')",
            (Kind::Postgres, _) => "v::text",
            (Kind::Sqlite, _) => {
                "CASE typeof(v) WHEN 'blob' THEN '0x' || hex(v) WHEN 'real' THEN \
                 CASE WHEN abs(v) = 9e999 THEN replace(v, 'Inf', '1e999') WHEN CAST(printf('%!.15g', v) AS REAL) = v THEN printf('%!.15g', v) ELSE printf('%!.17g', v) END \
                 ELSE CAST(v AS TEXT) END"
            }
        }
    }

    /// What every row holds, by its id
    pub async fn held(&self, table: &str, case: &TypeCase) -> BTreeMap<i64, Held> {
        let sql = format!(
            "SELECT id, {}, {} FROM {table} ORDER BY id",
            self.print_sql(case),
            self.text_sql(case)
        );
        let run = match self.query(table, &sql).await {
            Ok(run) => run,
            Err(error) => panic!("{error}\n{sql}"),
        };
        let rows = &run.results[0].rows;
        rows.iter()
            .map(|row| {
                let id = text_of(&row[0]).expect("an id").parse().expect("an id");
                let print = text_of(&row[1]).unwrap_or_else(|| "NULL".to_string());
                (
                    id,
                    Held {
                        print,
                        text: text_of(&row[2]),
                    },
                )
            })
            .collect()
    }

    pub fn request(&self, table: &str, filter: &str) -> PageRequest {
        PageRequest {
            database: self.place.clone(),
            table: table.to_string(),
            filter: filter.to_string(),
            order_by: String::new(),
            descending: false,
            offset: 0,
            limit: 1000,
            known_total: None,
            cancel_key: String::new(),
            skip_count: false,
            listed_for: None,
        }
    }

    pub async fn page(&self, table: &str, filter: &str) -> Result<TablePage, String> {
        self.driver.table_page(&self.request(table, filter)).await
    }

    /// The cells of the column v as the grid copies them, by the id of their row: what a paste of one writes
    pub async fn copied(&self, table: &str, case: &TypeCase) -> Vec<Copied> {
        let page = self.page(table, "").await.unwrap();
        let place_of = |name: &str| {
            let is_it = |column: &ozden_db_core::ColumnInfo| column.name == name;
            page.info.columns.iter().position(is_it).expect("a column")
        };
        let (id_place, v_place) = (place_of("id"), place_of("v"));
        // The page writes a file only into a column of bytes
        let takes_bytes = page.info.columns[v_place].kind == "binary" && !self.is_shape(case);
        let mut cells = Vec::new();
        for (row_place, row) in page.rows.iter().enumerate() {
            let id: i64 = text_of(&row[id_place])
                .expect("an id")
                .parse()
                .expect("an id");
            let mut edit = CellEdit {
                column: "v".to_string(),
                value: None,
                is_text: page.number_texts.contains(&(row_place, v_place)),
                ..Default::default()
            };
            match &row[v_place] {
                CellValue::Null => {}
                CellValue::Text(text) => edit.value = Some(text.clone()),
                // A cell of bytes: saved to a file, then loaded from it
                CellValue::Binary { binary, hex } => {
                    let cell = CellRequest {
                        key: vec![Some(id.to_string())],
                        column: "v".to_string(),
                        bytes_start: BytesStart {
                            binary: *binary as u64,
                            hex: hex.clone(),
                        },
                    };
                    let bytes = self.driver.cell_bytes(&self.place, table, &cell).await;
                    edit.file = Some("file".to_string());
                    edit.bytes = Some(Arc::new(bytes.unwrap_or_default()));
                }
            }
            let read = read_cell("v", &row[v_place]);
            let is_bytes = matches!(row[v_place], CellValue::Binary { .. });
            cells.push(Copied {
                id,
                edit,
                read,
                is_read_only: is_bytes && !takes_bytes,
            });
        }
        cells
    }

    /// A bit field or a shape of MySQL: bytes that are no file, so the page does not write them
    fn is_shape(&self, case: &TypeCase) -> bool {
        self.kind == Kind::MySql && matches!(case.form, Form::Bits | Form::Shape)
    }

    pub async fn save(&self, table: &str, edits: &TableEdits) -> Result<u64, String> {
        self.driver.save_changes(&self.place, table, edits).await
    }

    pub async fn export(&self, table: &str, format: ExportFormat) -> (Vec<u8>, Vec<String>) {
        let mut file = Vec::new();
        let written = self
            .driver
            .export_table(&self.request(table, ""), format, &mut file)
            .await;
        match written {
            Ok(exported) => (file, exported.retyped),
            Err(error) => panic!("{:?} {table}: the export: {error}", self.kind),
        }
    }

    /// A CSV file with the columns id and v
    pub async fn import(&self, table: &str, file: &[u8]) -> Result<u64, String> {
        let import = CsvImport {
            database: self.place.clone(),
            table: table.to_string(),
            options: CsvOptions {
                delimiter: ",".to_string(),
                has_header: true,
            },
            columns: vec![Some("id".to_string()), Some("v".to_string())],
        };
        let mut input = file;
        self.driver.import_csv(&import, &mut input).await
    }

    /// The table in a file of a whole database
    async fn database_file(&self, table: &str, content: DumpContent) -> PathBuf {
        let request = DatabaseExport {
            database: self.place.clone(),
            content,
            tables: Some(vec![table.to_string()]),
            cancel_key: String::new(),
        };
        let mut text = Vec::new();
        let progress = Progress::default();
        let exported = self.driver.export_database(&request, &progress, &mut text);
        if let Err(error) = exported.await {
            panic!("{:?} {table}: the export: {error}", self.kind);
        }
        let name = format!("{SQLITE_FILE_START}{:?}-{table}.sql", self.kind);
        let file = std::env::temp_dir().join(name);
        std::fs::write(&file, &text).unwrap();
        file
    }

    /// The table in a new database, made from a file of the whole one
    pub async fn new_database(&self, table: &str) -> Result<Bench, String> {
        let file = self.database_file(table, DumpContent::All).await;
        let mut copy = Bench {
            kind: self.kind,
            driver: self.driver.clone(),
            place: format!("{MYSQL_DATABASE}_{table}"),
            path: self.path.clone(),
        };
        copy.drop_database().await;
        let progress = Progress::default();
        let imported = if self.kind == Kind::Sqlite {
            let new_file = copy.sqlite_file();
            let imported = import_to_new_sqlite_file(&file, &new_file, &progress);
            if imported.is_ok() {
                let new_file = new_file.to_string_lossy().to_string();
                copy.driver = open(&settings(self.kind, new_file)).await;
                copy.place = "main".to_string();
            }
            imported
        } else {
            let request = DatabaseImport {
                database: copy.place.clone(),
                cancel_key: String::new(),
            };
            let imported = self.driver.import_database(&request, &file, &progress);
            imported.await
        };
        std::fs::remove_file(file).unwrap();
        // WHY: the session of the table stays in its own database
        self.driver.close_session(table).await;
        imported.map(|_| copy)
    }

    fn sqlite_file(&self) -> PathBuf {
        std::env::temp_dir().join(format!("{SQLITE_FILE_START}{}-new.sqlite", self.path))
    }

    /// Drops the database of new_database()
    pub async fn drop_database(&self) {
        let word = match self.kind {
            Kind::MySql => format!("DATABASE IF EXISTS {}", self.place),
            Kind::Postgres => format!("SCHEMA IF EXISTS {} CASCADE", self.place),
            Kind::Sqlite => {
                let _ = std::fs::remove_file(self.sqlite_file());
                return;
            }
        };
        let drop = format!("DROP {word}");
        let run = self.driver.run_query("", &drop, true).await.unwrap();
        assert_eq!(run.error, None, "{drop}");
    }

    /// Empties the table and gives it its rows again, from a file of only the rows
    pub async fn rows_again(&self, table: &str) -> Result<(), String> {
        let file = self.database_file(table, DumpContent::Rows).await;
        self.run(table, &format!("DELETE FROM {table}")).await;
        let request = DatabaseImport {
            database: self.place.clone(),
            cancel_key: String::new(),
        };
        let progress = Progress::default();
        let imported = self.driver.import_database(&request, &file, &progress);
        let imported = imported.await.map(|_| ());
        std::fs::remove_file(file).unwrap();
        imported
    }

    /// The tables of a path that passed are not kept
    pub async fn close(&self, count: usize) {
        if self.kind == Kind::Postgres {
            self.run(&self.path, &format!("DROP SCHEMA {} CASCADE", self.place))
                .await;
        } else {
            for number in 0..count {
                self.run(
                    &self.path,
                    &format!("DROP TABLE IF EXISTS {}", self.table(number)),
                )
                .await;
            }
        }
        self.driver.close().await;
    }
}

pub fn text_of(value: &CellValue) -> Option<String> {
    match value {
        CellValue::Null => None,
        CellValue::Text(text) => Some(text.clone()),
        CellValue::Binary { hex, .. } => Some(format!("0x{hex}")),
    }
}

/// A cell as the page says it read it (RowChange::old): bytes by their size and first bytes
pub fn read_cell(column: &str, value: &CellValue) -> CellEdit {
    let mut read = CellEdit {
        column: column.to_string(),
        ..Default::default()
    };
    match value {
        CellValue::Null => {}
        CellValue::Text(text) => read.value = Some(text.clone()),
        CellValue::Binary { binary, hex } => {
            read.bytes_start = Some(BytesStart {
                binary: *binary as u64,
                hex: hex.clone(),
            });
        }
    }
    read
}

/// An UPDATE of the cell v of the row with this id
pub fn update_of(id: i64, value: CellEdit, old: Vec<CellEdit>) -> TableEdits {
    TableEdits {
        updates: vec![RowChange {
            key: vec![Some(id.to_string())],
            values: vec![value],
            old,
        }],
        ..Default::default()
    }
}

/// A new row with this id and the cell v
pub fn insert_of(id: i64, value: CellEdit) -> TableEdits {
    let id = CellEdit {
        column: "id".to_string(),
        value: Some(id.to_string()),
        ..Default::default()
    };
    TableEdits {
        inserts: vec![vec![id, value]],
        ..Default::default()
    }
}

/// The row with this id is deleted, with what the page read of it
pub fn delete_of(id: i64, read: CellEdit) -> TableEdits {
    let id_read = CellEdit {
        column: "id".to_string(),
        value: Some(id.to_string()),
        ..Default::default()
    };
    TableEdits {
        key_columns: vec!["id".to_string()],
        deletes: vec![vec![Some(id.to_string())]],
        deleted_old: vec![vec![id_read, read]],
        ..Default::default()
    }
}

/// A CSV file of one row: every value in quotes, so an empty text is no NULL
pub fn csv_of(id: i64, text: &str) -> Vec<u8> {
    format!("id,v\r\n{id},\"{}\"\r\n", text.replace('"', "\"\"")).into_bytes()
}
