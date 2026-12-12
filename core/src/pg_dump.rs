// Bismillah
//
// pg_dump.rs - Ozden DB v0.4
// A SCHEMA OF POSTGRESQL INTO A FILE (dump.rs). The catalog is read in one transaction (a repeatable read), with the
// schema alone in the search path: the server then writes every definition without the name of the schema, so the file
// goes into a schema of any name. What a thing needs comes before it (pg_depend: a type before its table, a function before
// the check that calls it); the indexes, the foreign keys and the triggers come after the rows. What the file can not hold
// is said, with what needs it.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::dump::{
    list_names, names_database, order_by_needs, DatabaseExport, DatabaseExported, DumpContent,
    DumpHead, DumpWriter, DumpedTable, Progress, EXTENSION_PART, NEVER_IN_FILE_TEXT,
};
use crate::export::{export_columns, ExportFormat, SqlDialect, SqlNames};
use crate::pg_schema::{
    column_line, index_sql, read_numbers, read_own_sequences, read_sequences, OwnSequence,
};
use crate::postgres::{
    describe, make_dump_sql, quote, quoted_names, read_columns, read_table_info, write_dump_rows,
    Conn, SAME_TEXT_IN_ANY_SESSION,
};
use crate::{DbResult, TableInfo};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, Row};

/// A thing of the catalog: the oid of its catalog, and its own
type Key = (u32, u32);
/// The oids of the catalogs (the same on every server)
const PG_CLASS: u32 = 1259;
const PG_TYPE: u32 = 1247;
const PG_PROC: u32 = 1255;
const PG_COLLATION: u32 = 3456;
const PG_CONSTRAINT: u32 = 2606;
/// The oids under it are of PostgreSQL itself
const FIRST_OWN_OID: u32 = 16384;
const OF_NO_EXTENSION: &str = "NOT EXISTS (SELECT 1 FROM pg_depend e WHERE e.objid = o.oid \
     AND e.classid = o.tableoid AND e.deptype = 'e')";

pub(crate) async fn export_database(
    conn: &Conn,
    version: &str,
    request: &DatabaseExport,
    progress: &Progress,
    out: &mut (dyn Write + Send),
) -> DbResult<DatabaseExported> {
    open_snapshot(&conn.client, &request.database).await?;
    let mut notes = vec![NEVER_IN_FILE_TEXT.to_string()];
    let schema = Schema::read(&conn.client, request, progress, &mut notes).await?;
    let head = DumpHead {
        kind: "postgres".to_string(),
        content: request.content,
        source: format!("{} (PostgreSQL {version})", request.database),
        charset: String::new(),
    };
    let mut file = DumpWriter::start(out, &head, progress)?;
    file.other_lines(START_LINES)?;
    for extension in &schema.extensions {
        let statement = format!("CREATE EXTENSION IF NOT EXISTS {}", quote(extension));
        file.statement(EXTENSION_PART, extension, &statement)?;
    }
    file.other_lines(&place_lines(&request.database, request.content))?;
    if request.content.has_structure() {
        for object in &schema.objects {
            file.statement(object.part, &object.name, &object.statement)?;
        }
    } else {
        for table in &schema.tables {
            file.columns(&table.info.table, &columns_of(&conn.client, table).await?)?;
        }
    }
    let mut exported = DatabaseExported::default();
    for table in &schema.tables {
        let rows = match request.content.has_rows() {
            true => write_table(conn, table, &mut file).await?,
            false => 0,
        };
        exported.tables.push(DumpedTable {
            name: table.info.table.clone(),
            rows,
        });
    }
    if request.content.has_structure() {
        for object in &schema.after_rows {
            file.statement(object.part, &object.name, &object.statement)?;
        }
        // WHY after them: the sequence of a serial is found by its column, which it belongs to only then
        write_numbers(&conn.client, &schema, request.content, &mut file).await?;
        for (name, comment) in read_comments(&conn.client, &schema).await? {
            file.statement("comment", &name, &comment)?;
        }
    }
    file.other_lines("\nCOMMIT;\n")?;
    exported.notes = notes;
    file.finish(&exported)?;
    Ok(exported)
}

/// WHY row_security off: with it on, a table with a policy gives only the rows this user may see, and says nothing; off,
/// the server refuses the read
async fn open_snapshot(client: &Client, schema: &str) -> DbResult<()> {
    client
        .batch_execute(&format!(
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY; {SAME_TEXT_IN_ANY_SESSION}; \
             SET LOCAL TimeZone = 'UTC'; SET LOCAL row_security = off; SET LOCAL statement_timeout = 0; \
             SET LOCAL search_path TO {}",
            quote(schema)
        ))
        .await
        .map_err(describe)
}

/// The lines for psql (an import of Ozden DB sets its session itself). WHY one transaction: a file run where its tables are
/// stops at the first one, and changes nothing
const START_LINES: &str =
    "\nSET client_encoding = 'UTF8';\nSET standard_conforming_strings = on;\n\
                           SET check_function_bodies = off;\nSET xmloption = content;\nBEGIN;\n";

/// Where psql makes the things of the file (an import of Ozden DB makes the schema with the name the person writes)
fn place_lines(schema: &str, content: DumpContent) -> String {
    let schema = quote(schema);
    let make = match content.has_structure() {
        true => format!("CREATE SCHEMA IF NOT EXISTS {schema};\n"),
        false => String::new(),
    };
    format!("\n{make}SET LOCAL search_path TO {schema};\n")
}

/// The columns the rows of a table have in the file, and their types
async fn columns_of(client: &Client, table: &Table) -> DbResult<Vec<(String, String)>> {
    let written = export_columns(&table.info, ExportFormat::Sql);
    let mut types = read_column_types(client, table.oid).await?;
    types.retain(|(name, _)| written.iter().any(|column| &column.name == name));
    Ok(types)
}

/// The columns of a table and their types. WHY a type of the schema itself or of an extension without its schema: it is the
/// same type in a schema of another name
pub(crate) async fn read_column_types(
    client: &Client,
    table: u32,
) -> DbResult<Vec<(String, String)>> {
    let rows = query(
        client,
        "SELECT a.attname::text, CASE WHEN p.is_near AND starts_with(p.type_name, p.place) \
                THEN substr(p.type_name, length(p.place) + 1) ELSE p.type_name END \
         FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_type t ON t.oid = a.atttypid, \
         LATERAL (SELECT format_type(a.atttypid, a.atttypmod) AS type_name, quote_ident(n.nspname) || '.' AS place, \
                         n.oid = c.relnamespace OR EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_type'::regclass \
                              AND d.objid = e.oid AND d.deptype = 'e') AS is_near \
                  FROM pg_type e JOIN pg_namespace n ON n.oid = e.typnamespace \
                  WHERE e.oid = CASE WHEN t.typcategory = 'A' AND t.typelem <> 0 THEN t.typelem ELSE t.oid END) p \
         WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum",
        &[&table],
    )
    .await?;
    Ok(rows.iter().map(|row| (row.get(0), row.get(1))).collect())
}

// *** THE THINGS OF THE SCHEMA

/// A statement of the file and what it makes
struct Object {
    key: Key,
    /// "type", "function", "table", "index"...
    part: &'static str,
    name: String,
    statement: String,
}

/// A table whose rows are written (a partitioned one: with the rows of its partitions)
struct Table {
    oid: u32,
    info: TableInfo,
    /// Others inherit from it: its own rows are read with ONLY
    is_parent: bool,
    sequences: Vec<OwnSequence>,
}

#[derive(Default)]
struct Schema {
    /// What comes before the rows, each after what it needs
    objects: Vec<Object>,
    tables: Vec<Table>,
    /// The indexes, the foreign keys, the triggers...
    after_rows: Vec<Object>,
    /// The sequences of no column
    sequences: Vec<OwnSequence>,
    extensions: Vec<String>,
}

/// A table or a view as pg_class has it
struct Relation {
    oid: u32,
    name: String,
    relkind: String,
    is_unlogged: bool,
    /// " WITH (fillfactor='70')" or ""
    options: String,
    is_partition: bool,
    is_populated: bool,
    /// "FOR VALUES FROM (...) TO (...)"
    bound: Option<String>,
    /// "RANGE (day)"
    partition_key: Option<String>,
    /// The tables it inherits from, or the one it is a partition of
    parents: Vec<u32>,
    /// 'ENABLE', 'FORCE' ROW LEVEL SECURITY
    security: Vec<String>,
}

impl Relation {
    fn key(&self) -> Key {
        (PG_CLASS, self.oid)
    }

    fn is_view(&self) -> bool {
        self.relkind == "v" || self.relkind == "m"
    }
}

/// What the others need of a thing that is not in the file. Ex: "the table orders"
type Missing = HashMap<Key, String>;

impl Schema {
    async fn read(
        client: &Client,
        request: &DatabaseExport,
        progress: &Progress,
        notes: &mut Vec<String>,
    ) -> DbResult<Self> {
        let oid = read_schema_oid(client, &request.database).await?;
        let relations = read_relations(client, oid).await?;
        let taken = choose_relations(&relations, request, notes);
        let mut schema = Self {
            tables: read_tables(client, &request.database, &taken, &relations, progress).await?,
            ..Default::default()
        };
        if !request.content.has_structure() {
            schema.tables = in_order_of_keys(std::mem::take(&mut schema.tables), notes);
            return Ok(schema);
        }
        let mut missing: Missing = relations
            .iter()
            .filter(|relation| !taken.iter().any(|other| other.oid == relation.oid))
            .map(|relation| (relation.key(), relation.name.clone()))
            .collect();
        let mut objects = read_collations(client, oid).await?;
        objects.extend(read_types(client, oid).await?);
        objects.extend(read_functions(client, &request.database, oid).await?);
        for relation in &taken {
            progress.add(&relation.name, 0);
            progress.check()?;
            objects.push(make_relation(client, relation, &relations, &request.database).await?);
        }
        let owners = read_owners(client, oid).await?;
        let sequences = read_sequences(client, oid).await?;
        let needs = read_needs(client, &objects, &sequences, &owners).await?;
        for sequence in sequences {
            let key = (PG_CLASS, sequence.oid);
            let is_owned = sequence.table_oid.is_some();
            let is_used = needs.iter().any(|(user, need)| {
                *need == key && objects.iter().any(|object| object.key == *user)
            });
            let has_owner = taken
                .iter()
                .any(|table| Some(table.oid) == sequence.table_oid);
            if is_owned && !has_owner && !is_used {
                continue;
            }
            objects.push(Object {
                key,
                part: "sequence",
                name: sequence.name.clone(),
                statement: sequence.create_sql(&quote(&sequence.name)),
            });
            if !has_owner {
                schema.sequences.push(sequence);
            }
        }
        schema.after_rows =
            read_after_rows(client, &request.database, &taken, &schema.tables).await?;
        note_policies(client, &taken, notes).await?;
        let left = read_left(client, oid, &objects, &schema.after_rows, &missing, &owners).await?;
        if !left.is_empty() {
            notes.push(format!(
                "Not in the file: {}.",
                list_names(&names_of(&left))
            ));
        }
        missing.extend(left);
        leave_out(&mut objects, &needs, &mut missing, notes);
        let written: HashSet<Key> = objects.iter().map(|object| object.key).collect();
        schema
            .keep_after_rows(client, &owners, &missing, &written, notes)
            .await?;
        schema.objects = order_by_needs(objects, |object, other| {
            needs.contains(&(object.key, other.key))
        });
        schema.note_outside(client, oid, &owners, notes).await?;
        schema.note_names(&request.database, notes);
        if request.content == DumpContent::All {
            schema.refresh_views(&taken);
        } else {
            note_empty_views(&taken, notes);
        }
        Ok(schema)
    }

    /// The statements after the rows that need a thing the file does not have go away. WHY a foreign key also when the
    /// other table is in another schema: a copy must not hold on to the tables of others
    async fn keep_after_rows(
        &mut self,
        client: &Client,
        owners: &HashMap<Key, Key>,
        missing: &Missing,
        written: &HashSet<Key>,
        notes: &mut Vec<String>,
    ) -> DbResult<()> {
        let keys: Vec<Key> = self.after_rows.iter().map(|object| object.key).collect();
        let needs = read_depends(client, &keys).await?;
        let mut outside: HashMap<Key, String> = HashMap::new();
        for (user, need) in &needs {
            let need = owner_of(*need, owners);
            let is_key = self
                .after_rows
                .iter()
                .any(|object| object.key == *user && object.part == "key");
            if let Some(name) = missing.get(&need) {
                outside.insert(*user, name.clone());
            } else if is_key && need.0 == PG_CLASS && !written.contains(&need) {
                outside.insert(*user, describe_one(client, need).await?);
            }
        }
        let (kept, left): (Vec<Object>, Vec<Object>) = std::mem::take(&mut self.after_rows)
            .into_iter()
            .partition(|object| !outside.contains_key(&object.key));
        self.after_rows = kept;
        for object in left {
            let word = match object.part {
                "key" => "foreign key",
                part => part,
            };
            notes.push(format!(
                "Not in the file: the {word} {}, which needs {}, and that is not in the file.",
                object.name, outside[&object.key]
            ));
        }
        Ok(())
    }

    /// What the file needs of the database it goes into: the extensions, and the things of other schemas
    async fn note_outside(
        &mut self,
        client: &Client,
        schema_oid: u32,
        owners: &HashMap<Key, Key>,
        notes: &mut Vec<String>,
    ) -> DbResult<()> {
        let mut users: Vec<Key> = owners.keys().copied().collect();
        let written: HashSet<Key> = self.keys().collect();
        users.retain(|user| written.contains(&owner_of(*user, owners)) || written.contains(user));
        users.extend(&written);
        let mut outside: Vec<Key> = read_depends(client, &users)
            .await?
            .into_iter()
            .map(|(_, need)| need)
            .filter(|need| need.1 >= FIRST_OWN_OID && !written.contains(&owner_of(*need, owners)))
            .collect();
        outside.sort_unstable();
        outside.dedup();
        let (classes, oids) = halves(&outside);
        // WHY the element of an array: the array of a type of an extension does not belong to the extension itself
        let rows = client
            .query(
                "WITH o AS (SELECT o.classid, COALESCE(t.typelem, o.objid) AS objid \
                       FROM unnest($1::oid[], $2::oid[]) AS o(classid, objid) \
                       LEFT JOIN pg_type t ON o.classid = 'pg_type'::regclass AND t.oid = o.objid \
                            AND t.typcategory = 'A' AND t.typelem <> 0) \
                 SELECT DISTINCT x.extname::text, \
                        CASE WHEN x.oid IS NULL THEN pg_describe_object(o.classid, o.objid, 0) END \
                 FROM o LEFT JOIN pg_depend d ON d.classid = o.classid AND d.objid = o.objid AND d.deptype = 'e' \
                 LEFT JOIN pg_extension x ON x.oid = d.refobjid \
                 WHERE x.oid IS NOT NULL OR NOT EXISTS (SELECT 1 FROM pg_depend n WHERE n.classid = o.classid \
                       AND n.objid = o.objid AND n.refclassid = 'pg_namespace'::regclass AND n.refobjid = $3) \
                 ORDER BY 1, 2",
                &[&classes, &oids, &schema_oid],
            )
            .await
            .map_err(describe)?;
        self.extensions = rows.iter().filter_map(|row| row.get(0)).collect();
        let others: Vec<String> = rows.iter().filter_map(|row| row.get(1)).collect();
        if !self.extensions.is_empty() {
            notes.push(format!(
                "The database the file goes into must have the extensions {}.",
                list_names(&self.extensions)
            ));
        }
        if !others.is_empty() {
            notes.push(format!(
                "The file needs things of other schemas, which are not in it: {}.",
                list_names(&others)
            ));
        }
        Ok(())
    }

    fn note_names(&self, schema: &str, notes: &mut Vec<String>) {
        let naming: Vec<String> = self
            .objects
            .iter()
            .filter(|object| names_database(&object.statement, schema))
            .map(|object| format!("the {} {}", object.part, object.name))
            .collect();
        if !naming.is_empty() {
            notes.push(format!(
                "The text of {} names the schema {schema}: in a schema of another name it still works on that one.",
                list_names(&naming)
            ));
        }
    }

    /// WHY after the rows: a materialized view is made empty, and keeps the rows its tables have when it is refreshed
    fn refresh_views(&mut self, taken: &[&Relation]) {
        let refreshed: Vec<Object> = self
            .objects
            .iter()
            .filter(|object| {
                taken.iter().any(|relation| {
                    relation.key() == object.key && relation.relkind == "m" && relation.is_populated
                })
            })
            .map(|object| Object {
                key: object.key,
                part: "refresh",
                name: object.name.clone(),
                statement: format!("REFRESH MATERIALIZED VIEW {}", quote(&object.name)),
            })
            .collect();
        self.after_rows.splice(0..0, refreshed);
    }

    fn keys(&self) -> impl Iterator<Item = Key> + '_ {
        self.objects
            .iter()
            .chain(&self.after_rows)
            .map(|object| object.key)
    }
}

fn note_empty_views(taken: &[&Relation], notes: &mut Vec<String>) {
    let names: Vec<String> = taken
        .iter()
        .filter(|relation| relation.relkind == "m")
        .map(|relation| relation.name.clone())
        .collect();
    if !names.is_empty() {
        notes.push(format!(
            "The file makes the materialized views {} without rows: REFRESH MATERIALIZED VIEW fills them.",
            list_names(&names)
        ));
    }
}

fn names_of(missing: &Missing) -> Vec<String> {
    let mut names: Vec<String> = missing.values().cloned().collect();
    names.sort();
    names
}

/// ([1, 2], [3, 4]) of [(1, 3), (2, 4)]: how a list of keys goes to the server
fn halves(keys: &[Key]) -> (Vec<u32>, Vec<u32>) {
    keys.iter().copied().unzip()
}

async fn query(client: &Client, sql: &str, params: &[&(dyn ToSql + Sync)]) -> DbResult<Vec<Row>> {
    client.query(sql, params).await.map_err(describe)
}

/// The name of a thing (an index: the one of its table, which a person knows). Ex: "table public.customers"
async fn describe_one(client: &Client, key: Key) -> DbResult<String> {
    let rows = query(
        client,
        "SELECT pg_describe_object($1::oid, COALESCE((SELECT i.indrelid FROM pg_index i \
                WHERE i.indexrelid = $2 AND $1 = 'pg_class'::regclass), $2::oid), 0)",
        &[&key.0, &key.1],
    )
    .await?;
    Ok(rows.first().and_then(|row| row.get(0)).unwrap_or_default())
}

pub(crate) async fn read_schema_oid(client: &Client, schema: &str) -> DbResult<u32> {
    let rows = query(
        client,
        "SELECT oid FROM pg_namespace WHERE nspname = $1",
        &[&schema],
    )
    .await?;
    match rows.first() {
        Some(row) => Ok(row.get(0)),
        None => Err(format!("There is no schema {schema}.")),
    }
}

// *** THE TABLES AND THE VIEWS

async fn read_relations(client: &Client, schema: u32) -> DbResult<Vec<Relation>> {
    let sql = format!(
        "SELECT o.oid, o.relname::text, o.relkind::text, o.relpersistence = 'u', \
                (SELECT ' WITH (' || string_agg(format('%I=%L', split_part(v, '=', 1), substr(v, strpos(v, '=') + 1)), ', ') \
                        || ')' FROM unnest(o.reloptions) v), \
                o.relispartition, o.relispopulated, pg_get_expr(o.relpartbound, o.oid), \
                CASE WHEN o.relkind = 'p' THEN pg_get_partkeydef(o.oid) END, \
                ARRAY(SELECT i.inhparent FROM pg_inherits i WHERE i.inhrelid = o.oid ORDER BY i.inhseqno), \
                o.relrowsecurity, o.relforcerowsecurity \
         FROM pg_class o WHERE o.relnamespace = $1 AND o.relkind IN ('r', 'p', 'f', 'v', 'm') AND {OF_NO_EXTENSION} \
         ORDER BY o.relname"
    );
    let rows = query(client, &sql, &[&schema]).await?;
    Ok(rows
        .iter()
        .map(|row| {
            let security = [(10, "ENABLE"), (11, "FORCE")]
                .iter()
                .filter(|(place, _)| row.get(*place))
                .map(|(_, word)| word.to_string())
                .collect();
            Relation {
                oid: row.get(0),
                name: row.get(1),
                relkind: row.get(2),
                is_unlogged: row.get(3),
                options: row.get::<_, Option<String>>(4).unwrap_or_default(),
                is_partition: row.get(5),
                is_populated: row.get(6),
                bound: row.get(7),
                partition_key: row.get(8),
                parents: row.get(9),
                security,
            }
        })
        .collect())
}

fn find(relations: &[Relation], oid: u32) -> Option<&Relation> {
    relations.iter().find(|relation| relation.oid == oid)
}

/// The partitioned table at the top of a partition (the relation itself when it is no partition, or one of a table
/// of another schema)
fn root_of<'a>(relation: &'a Relation, relations: &'a [Relation]) -> &'a Relation {
    let mut root = relation;
    while root.is_partition {
        let parent = root.parents.first().and_then(|oid| find(relations, *oid));
        let Some(parent) = parent else {
            break;
        };
        root = parent;
    }
    root
}

/// The relations of the request. A partition goes with its table
fn choose_relations<'a>(
    relations: &'a [Relation],
    request: &DatabaseExport,
    notes: &mut Vec<String>,
) -> Vec<&'a Relation> {
    let mut foreign = Vec::new();
    let mut alone = Vec::new();
    let mut taken = Vec::new();
    for relation in relations {
        let root = root_of(relation, relations);
        if !request.takes(&root.name) {
            continue;
        }
        if relation.relkind == "f" {
            foreign.push(relation.name.clone());
            continue;
        }
        if root.is_partition && root.oid == relation.oid {
            alone.push(relation.name.clone());
        }
        taken.push(relation);
    }
    if !foreign.is_empty() {
        notes.push(format!(
            "Not in the file: the foreign tables {} (their rows are on another server).",
            list_names(&foreign)
        ));
    }
    if !alone.is_empty() {
        notes.push(format!(
            "{} is a partition of a table of another schema: in the file it is a table of its own.",
            list_names(&alone)
        ));
    }
    taken
}

async fn read_tables(
    client: &Client,
    schema: &str,
    taken: &[&Relation],
    relations: &[Relation],
    progress: &Progress,
) -> DbResult<Vec<Table>> {
    let mut tables = Vec::new();
    for relation in taken {
        let is_root = root_of(relation, relations).oid == relation.oid;
        if relation.is_view() || !is_root {
            continue;
        }
        progress.add(&relation.name, 0);
        progress.check()?;
        tables.push(Table {
            oid: relation.oid,
            info: read_table_info(client, schema, &relation.name).await?,
            is_parent: relation.relkind == "r"
                && relations
                    .iter()
                    .any(|other| other.parents.contains(&relation.oid)),
            sequences: read_own_sequences(client, relation.oid).await?,
        });
    }
    Ok(tables)
}

/// WHY in this order when the rows are alone: they go into tables that are there, with their foreign keys
fn in_order_of_keys(tables: Vec<Table>, notes: &mut Vec<String>) -> Vec<Table> {
    let points_at = |table: &Table, other: &Table| {
        table.info.foreign_keys.iter().any(|key| {
            key.referenced_database == other.info.database
                && key.referenced_table == other.info.table
        })
    };
    let tables = order_by_needs(tables, points_at);
    let early: Vec<String> = tables
        .iter()
        .enumerate()
        .filter(|(place, table)| {
            tables[place + 1..]
                .iter()
                .any(|later| points_at(table, later))
        })
        .map(|(_, table)| table.info.table.clone())
        .collect();
    if !early.is_empty() {
        notes.push(format!(
            "The rows of {} point at rows that come later in the file, because the tables point at each other: an import of \
             the rows alone stops there.",
            list_names(&early)
        ));
    }
    tables
}

async fn make_relation(
    client: &Client,
    relation: &Relation,
    relations: &[Relation],
    schema: &str,
) -> DbResult<Object> {
    let name = quote(&relation.name);
    let options = &relation.options;
    let mut part = "view";
    let statement = if relation.is_view() {
        let rows = query(
            client,
            "SELECT pg_get_viewdef($1::oid, true)",
            &[&relation.oid],
        )
        .await?;
        let definition: String = rows[0].get(0);
        let definition = definition.trim_end().trim_end_matches(';');
        match relation.relkind.as_str() {
            "m" => {
                format!("CREATE MATERIALIZED VIEW {name}{options} AS\n{definition}\nWITH NO DATA")
            }
            _ => format!("CREATE VIEW {name}{options} AS\n{definition}"),
        }
    } else {
        part = "table";
        let parents = names_of_parents(relation, relations);
        let word = if relation.is_unlogged {
            "UNLOGGED TABLE"
        } else {
            "TABLE"
        };
        let key = match &relation.partition_key {
            Some(key) => format!(" PARTITION BY {key}"),
            None => String::new(),
        };
        let bound = relation.bound.as_deref().unwrap_or_default();
        match parents.first() {
            Some(parent) if relation.is_partition => {
                part = "partition";
                format!("CREATE {word} {name} PARTITION OF {parent} {bound}{key}{options}")
            }
            _ => {
                let lines = table_lines(client, relation, schema).await?.join(",\n    ");
                let inherits = match parents.is_empty() {
                    true => String::new(),
                    false => format!(" INHERITS ({})", parents.join(", ")),
                };
                format!("CREATE {word} {name} (\n    {lines}\n){inherits}{key}{options}")
            }
        }
    };
    Ok(Object {
        key: relation.key(),
        part,
        name: relation.name.clone(),
        statement,
    })
}

fn names_of_parents(relation: &Relation, relations: &[Relation]) -> Vec<String> {
    relation
        .parents
        .iter()
        .filter_map(|oid| find(relations, *oid))
        .map(|parent| quote(&parent.name))
        .collect()
}

/// The columns and the constraints of a table, as CREATE TABLE has them
async fn table_lines(client: &Client, relation: &Relation, schema: &str) -> DbResult<Vec<String>> {
    let own_place = format!("{}.", quoted_by_need(client, schema).await?);
    let sequences = read_own_sequences(client, relation.oid).await?;
    let mut lines: Vec<String> = read_columns(client, relation.oid)
        .await?
        .into_iter()
        .map(|mut column| {
            if let Some(collation) = column.collation.strip_prefix(&own_place) {
                column.collation = collation.to_string();
            }
            column_line(&column, &sequences)
        })
        .collect();
    let constraints = query(
        client,
        "SELECT format('CONSTRAINT %I %s', conname, pg_get_constraintdef(oid, true)) FROM pg_constraint \
         WHERE conrelid = $1 AND contype IN ('p', 'u', 'c', 'x') AND convalidated \
         ORDER BY contype <> 'p', contype, conname",
        &[&relation.oid],
    )
    .await?;
    lines.extend(constraints.iter().map(|row| row.get::<_, String>(0)));
    Ok(lines)
}

/// The name as the server writes it: in quotes only when it needs them
async fn quoted_by_need(client: &Client, name: &str) -> DbResult<String> {
    Ok(query(client, "SELECT quote_ident($1)", &[&name]).await?[0].get(0))
}

// *** THE TYPES AND THE FUNCTIONS

/// The objects of a query of (oid, name, statement)
async fn read_objects(
    client: &Client,
    catalog: u32,
    part: &'static str,
    sql: &str,
    params: &[&(dyn ToSql + Sync)],
) -> DbResult<Vec<Object>> {
    let rows = query(client, sql, params).await?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            Some(Object {
                key: (catalog, row.get(0)),
                part,
                name: row.get(1),
                statement: row.get::<_, Option<String>>(2)?,
            })
        })
        .collect())
}

/// WHY to_jsonb: the column of the locale has another name in each version of the server
async fn read_collations(client: &Client, schema: u32) -> DbResult<Vec<Object>> {
    let sql = format!(
        "SELECT o.oid, o.collname::text, format('CREATE COLLATION %I (%s%s%s)', o.collname, \
                CASE o.collprovider \
                     WHEN 'c' THEN format('PROVIDER = libc, LC_COLLATE = %L, LC_CTYPE = %L', o.collcollate, o.collctype) \
                     ELSE format('PROVIDER = %s, LOCALE = %L', CASE o.collprovider WHEN 'i' THEN 'icu' ELSE 'builtin' END, \
                          COALESCE(j.j->>'colllocale', j.j->>'colliculocale', o.collcollate::text)) END, \
                CASE WHEN NOT o.collisdeterministic THEN ', DETERMINISTIC = false' END, \
                ', RULES = ' || quote_literal(j.j->>'collicurules')) \
         FROM pg_collation o CROSS JOIN LATERAL (SELECT to_jsonb(o) AS j) j \
         WHERE o.collnamespace = $1 AND {OF_NO_EXTENSION} ORDER BY o.collname"
    );
    read_objects(client, PG_COLLATION, "collation", &sql, &[&schema]).await
}

async fn read_types(client: &Client, schema: u32) -> DbResult<Vec<Object>> {
    const COLLATED: &str =
        "CASE WHEN {c} <> 0 AND {c} <> {t} THEN ' COLLATE ' || {c}::regcollation::text END";
    let collation_of = |own: &str, usual: &str| COLLATED.replace("{c}", own).replace("{t}", usual);
    let sql = format!(
        "SELECT o.oid, o.typname::text, CASE o.typtype \
         WHEN 'e' THEN format('CREATE TYPE %I AS ENUM (%s)', o.typname, \
              (SELECT string_agg(quote_literal(e.enumlabel), ', ' ORDER BY e.enumsortorder) \
               FROM pg_enum e WHERE e.enumtypid = o.oid)) \
         WHEN 'c' THEN format('CREATE TYPE %I AS (%s)', o.typname, \
              (SELECT string_agg(format('%I %s%s', a.attname, format_type(a.atttypid, a.atttypmod), {of_column}), ', ' \
                                 ORDER BY a.attnum) \
               FROM pg_attribute a JOIN pg_type t ON t.oid = a.atttypid \
               WHERE a.attrelid = o.typrelid AND a.attnum > 0 AND NOT a.attisdropped)) \
         WHEN 'd' THEN format('CREATE DOMAIN %I AS %s%s%s%s%s', o.typname, format_type(o.typbasetype, o.typtypmod), \
              {of_domain}, ' DEFAULT ' || pg_get_expr(o.typdefaultbin, 0), CASE WHEN o.typnotnull THEN ' NOT NULL' END, \
              (SELECT string_agg(format(' CONSTRAINT %I %s', n.conname, pg_get_constraintdef(n.oid, true)), '' \
                                 ORDER BY n.conname) \
               FROM pg_constraint n WHERE n.contypid = o.oid AND n.contype = 'c')) \
         WHEN 'r' THEN (SELECT format('CREATE TYPE %I AS RANGE (SUBTYPE = %s%s%s%s%s)', o.typname, \
                     format_type(r.rngsubtype, NULL), \
                     CASE WHEN NOT p.opcdefault THEN format(', SUBTYPE_OPCLASS = %I.%I', pn.nspname, p.opcname) END, \
                     CASE WHEN r.rngcollation <> 0 AND r.rngcollation <> s.typcollation \
                          THEN ', COLLATION = ' || r.rngcollation::regcollation::text END, \
                     CASE WHEN r.rngsubdiff <> 0 THEN ', SUBTYPE_DIFF = ' || r.rngsubdiff::regproc::text END, \
                     ', MULTIRANGE_TYPE_NAME = ' || (SELECT quote_ident(m.typname) FROM pg_type m \
                          WHERE m.oid = (to_jsonb(r)->>'rngmultitypid')::oid)) \
              FROM pg_range r JOIN pg_opclass p ON p.oid = r.rngsubopc JOIN pg_namespace pn ON pn.oid = p.opcnamespace \
              JOIN pg_type s ON s.oid = r.rngsubtype \
              WHERE r.rngtypid = o.oid AND r.rngcanonical = 0) \
         END \
         FROM pg_type o LEFT JOIN pg_type b ON b.oid = o.typbasetype LEFT JOIN pg_class c ON c.oid = o.typrelid \
         WHERE o.typnamespace = $1 AND (o.typtype IN ('e', 'd', 'r') OR (o.typtype = 'c' AND c.relkind = 'c')) \
               AND {OF_NO_EXTENSION} ORDER BY o.typname",
        of_column = collation_of("a.attcollation", "t.typcollation"),
        of_domain = collation_of("o.typcollation", "b.typcollation"),
    );
    read_objects(client, PG_TYPE, "type", &sql, &[&schema]).await
}

/// WHY the name is made again: the server always writes a function with its schema. WHY not the ones that belong to a
/// type ('i'): a range is made with them
async fn read_functions(client: &Client, name: &str, schema: u32) -> DbResult<Vec<Object>> {
    let sql = format!(
        "SELECT o.oid, format('%I(%s)', o.proname, pg_get_function_identity_arguments(o.oid)), \
                CASE WHEN o.prokind <> 'a' THEN rtrim(pg_get_functiondef(o.oid), E'\\n') END, o.prokind::text \
         FROM pg_proc o WHERE o.pronamespace = $1 AND {OF_NO_EXTENSION} \
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = o.tableoid AND d.objid = o.oid AND d.deptype = 'i') \
         ORDER BY o.proname, 2"
    );
    let mut functions = read_objects(client, PG_PROC, "function", &sql, &[&schema]).await?;
    let place = format!("{}.", quoted_by_need(client, name).await?);
    for function in &mut functions {
        for word in ["FUNCTION ", "PROCEDURE "] {
            let start = format!("CREATE OR REPLACE {word}");
            if let Some(rest) = function.statement.strip_prefix(&format!("{start}{place}")) {
                function.statement = format!("{start}{rest}");
                break;
            }
        }
    }
    Ok(functions)
}

// *** WHAT NEEDS WHAT

/// The parts of the things of the schema, each with the thing it belongs to: a default, a constraint and the row type
/// of a table, the rule of a view, the array of a type
async fn read_owners(client: &Client, schema: u32) -> DbResult<HashMap<Key, Key>> {
    let rows = query(
        client,
        "SELECT 'pg_class'::regclass::oid, c.oid, 'pg_type'::regclass::oid, c.reltype \
                FROM pg_class c WHERE c.relnamespace = $1 AND c.relkind = 'c' \
         UNION ALL SELECT t.tableoid, t.oid, c.tableoid, c.oid FROM pg_type t JOIN pg_class c ON c.oid = t.typrelid \
                WHERE c.relnamespace = $1 AND c.relkind <> 'c' \
         UNION ALL SELECT t.tableoid, t.oid, t.tableoid, t.typelem FROM pg_type t \
                WHERE t.typnamespace = $1 AND t.typcategory = 'A' AND t.typelem <> 0 \
         UNION ALL SELECT t.tableoid, (to_jsonb(r)->>'rngmultitypid')::oid, t.tableoid, r.rngtypid \
                FROM pg_range r JOIN pg_type t ON t.oid = r.rngtypid \
                WHERE t.typnamespace = $1 AND to_jsonb(r) ? 'rngmultitypid' \
         UNION ALL SELECT d.tableoid, d.oid, c.tableoid, c.oid FROM pg_attrdef d JOIN pg_class c ON c.oid = d.adrelid \
                WHERE c.relnamespace = $1 \
         UNION ALL SELECT n.tableoid, n.oid, c.tableoid, c.oid FROM pg_constraint n JOIN pg_class c ON c.oid = n.conrelid \
                WHERE c.relnamespace = $1 AND n.contype <> 'f' AND n.convalidated \
         UNION ALL SELECT n.tableoid, n.oid, t.tableoid, t.oid FROM pg_constraint n JOIN pg_type t ON t.oid = n.contypid \
                WHERE t.typnamespace = $1 \
         UNION ALL SELECT r.tableoid, r.oid, c.tableoid, c.oid FROM pg_rewrite r JOIN pg_class c ON c.oid = r.ev_class \
                WHERE c.relnamespace = $1 AND r.rulename = '_RETURN' \
         UNION ALL SELECT x.tableoid, x.oid, c.tableoid, c.oid FROM pg_index i JOIN pg_class x ON x.oid = i.indexrelid \
                JOIN pg_class c ON c.oid = i.indrelid WHERE c.relnamespace = $1",
        &[&schema],
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| ((row.get(0), row.get(1)), (row.get(2), row.get(3))))
        .collect())
}

fn owner_of(key: Key, owners: &HashMap<Key, Key>) -> Key {
    let mut owner = key;
    while let Some(next) = owners.get(&owner) {
        owner = *next;
    }
    owner
}

/// (a thing, what it needs) for each of keys, as pg_depend has them
async fn read_depends(client: &Client, keys: &[Key]) -> DbResult<Vec<(Key, Key)>> {
    let (classes, oids) = halves(keys);
    let rows = query(
        client,
        "SELECT DISTINCT d.classid, d.objid, d.refclassid, d.refobjid FROM unnest($1::oid[], $2::oid[]) AS m(classid, objid) \
         JOIN pg_depend d ON d.classid = m.classid AND d.objid = m.objid \
         WHERE d.deptype IN ('n', 'a') AND d.refclassid <> 'pg_namespace'::regclass",
        &[&classes, &oids],
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| ((row.get(0), row.get(1)), (row.get(2), row.get(3))))
        .collect())
}

/// The pairs (a thing, another one it needs) among the things of the schema, the parts counted as their owners. WHY
/// without the indexes: they come after the rows
async fn read_needs(
    client: &Client,
    objects: &[Object],
    sequences: &[OwnSequence],
    owners: &HashMap<Key, Key>,
) -> DbResult<HashSet<(Key, Key)>> {
    let numbers: HashSet<Key> = sequences
        .iter()
        .map(|sequence| (PG_CLASS, sequence.oid))
        .collect();
    let mut keys: Vec<Key> = owners
        .iter()
        .filter(|(part, owner)| !(part.0 == PG_CLASS && owner.0 == PG_CLASS))
        .map(|(part, _)| *part)
        .collect();
    keys.extend(objects.iter().map(|object| object.key));
    let depends = read_depends(client, &keys).await?;
    Ok(depends
        .into_iter()
        .map(|(user, need)| (owner_of(user, owners), owner_of(need, owners)))
        // WHY not of a sequence: one that belongs to a column is made before its table
        .filter(|(user, need)| user != need && !numbers.contains(user))
        .collect())
}

/// Takes away what can not be made without a thing that is not in the file. WHY a table stays: its rows are worth more
/// than an import without a stop, and the note says where it stops
fn leave_out(
    objects: &mut Vec<Object>,
    needs: &HashSet<(Key, Key)>,
    missing: &mut Missing,
    notes: &mut Vec<String>,
) {
    let needed_by = |object: &Object, missing: &Missing| {
        needs
            .iter()
            .filter(|(user, _)| *user == object.key)
            .find_map(|(_, need)| missing.get(need).cloned())
    };
    let is_table = |object: &Object| object.part == "table" || object.part == "partition";
    loop {
        let found = objects
            .iter()
            .enumerate()
            .filter(|(_, object)| !is_table(object))
            .find_map(|(place, object)| needed_by(object, missing).map(|need| (place, need)));
        let Some((place, need)) = found else {
            break;
        };
        let object = objects.remove(place);
        notes.push(format!(
            "Not in the file: the {} {}, which needs {need}, and that is not in the file.",
            object.part, object.name
        ));
        missing.insert(object.key, format!("the {} {}", object.part, object.name));
    }
    for object in objects.iter().filter(|object| is_table(object)) {
        if let Some(need) = needed_by(object, missing) {
            notes.push(format!(
                "The table {} needs {need}, which is not in the file: an import stops there.",
                object.name
            ));
        }
    }
}

/// The things of the schema no part of this file writes (an aggregate, an operator, a text search...)
async fn read_left(
    client: &Client,
    schema: u32,
    objects: &[Object],
    after_rows: &[Object],
    missing: &Missing,
    owners: &HashMap<Key, Key>,
) -> DbResult<Missing> {
    let sql = format!(
        "SELECT o.classid, o.oid, pg_describe_object(o.classid, o.oid, 0) FROM \
            (SELECT DISTINCT d.classid, d.classid AS tableoid, d.objid AS oid FROM pg_depend d \
             WHERE d.refclassid = 'pg_namespace'::regclass AND d.refobjid = $1 AND d.deptype = 'n') o \
         WHERE {OF_NO_EXTENSION} AND o.classid <> 'pg_extension'::regclass AND NOT EXISTS (SELECT 1 FROM pg_depend i \
                   WHERE i.classid = o.classid AND i.objid = o.oid AND i.deptype = 'i') \
               AND o.classid <> 'pg_default_acl'::regclass AND NOT (o.classid = 'pg_class'::regclass \
               AND EXISTS (SELECT 1 FROM pg_class c WHERE c.oid = o.oid AND c.relkind NOT IN ('r', 'p', 'f', 'v', 'm')))"
    );
    let written: HashSet<Key> = objects
        .iter()
        .chain(after_rows)
        .map(|object| object.key)
        .collect();
    let rows = query(client, &sql, &[&schema]).await?;
    Ok(rows
        .iter()
        .map(|row| ((row.get(0), row.get(1)), row.get::<_, String>(2)))
        .filter(|(key, _)| !written.contains(&owner_of(*key, owners)) && !missing.contains_key(key))
        .map(|(key, name)| (key, format!("the {name}")))
        .collect())
}

// *** WHAT COMES AFTER THE ROWS

/// The constraints that are not checked yet, the indexes, the foreign keys, the statistics, the rules, the triggers and
/// the security of the rows of the taken relations
async fn read_after_rows(
    client: &Client,
    schema: &str,
    taken: &[&Relation],
    tables: &[Table],
) -> DbResult<Vec<Object>> {
    let oids: Vec<u32> = taken.iter().map(|relation| relation.oid).collect();
    let place = format!("{}.", quoted_by_need(client, schema).await?);
    let mut objects = owned_sequences(tables);
    // WHY the ones of a partition here: PARTITION OF takes the ones of its table, and these are its own
    objects.extend(
        read_constraints(
            client,
            "constraint",
            "n.contype IN ('p', 'u', 'c', 'x') AND (NOT n.convalidated OR c.relispartition)",
            &oids,
        )
        .await?,
    );
    let indexes = format!("SELECT x.oid, x.relname::text, {} \
         FROM pg_index i JOIN pg_class x ON x.oid = i.indexrelid JOIN pg_class c ON c.oid = i.indrelid \
         WHERE i.indrelid = ANY($1) AND NOT x.relispartition AND NOT EXISTS (SELECT 1 FROM pg_constraint n \
               WHERE n.conindid = i.indexrelid AND n.conrelid = i.indrelid AND n.contype IN ('p', 'u', 'x')) \
         ORDER BY c.relname, x.relname", index_sql("pg_get_indexdef(i.indexrelid, 0, true)"));
    objects.extend(read_objects(client, PG_CLASS, "index", &indexes, &[&oids]).await?);
    objects.extend(read_constraints(client, "key", "n.contype = 'f'", &oids).await?);
    let statistics =
        "SELECT s.oid, s.stxname::text, pg_get_statisticsobjdef(s.oid) FROM pg_statistic_ext s \
         WHERE s.stxrelid = ANY($1) ORDER BY s.stxname";
    let mut statistics =
        read_objects(client, PG_STATISTIC_EXT, "statistics", statistics, &[&oids]).await?;
    for object in &mut statistics {
        object.statement = object.statement.replacen(&place, "", 1);
    }
    objects.extend(statistics);
    let rules = "SELECT r.oid, r.rulename::text, rtrim(pg_get_ruledef(r.oid, true), ';') \
         FROM pg_rewrite r JOIN pg_class c ON c.oid = r.ev_class \
         WHERE r.ev_class = ANY($1) AND r.rulename <> '_RETURN' ORDER BY c.relname, r.rulename";
    objects.extend(read_objects(client, PG_REWRITE, "rule", rules, &[&oids]).await?);
    // WHY to_jsonb: the column is of PostgreSQL 13 and later. A trigger with a parent is the copy a partition gets
    let triggers = "SELECT t.oid, t.tgname::text, pg_get_triggerdef(t.oid, true) \
         FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid \
         WHERE t.tgrelid = ANY($1) AND NOT t.tgisinternal AND COALESCE((to_jsonb(t)->>'tgparentid')::oid, 0) = 0 \
         ORDER BY c.relname, t.tgname";
    objects.extend(read_objects(client, PG_TRIGGER, "trigger", triggers, &[&oids]).await?);
    let switches = "SELECT t.oid, t.tgname::text, format('ALTER TABLE %I %s TRIGGER %I', c.relname, \
                CASE t.tgenabled WHEN 'D' THEN 'DISABLE' WHEN 'R' THEN 'ENABLE REPLICA' ELSE 'ENABLE ALWAYS' END, t.tgname) \
         FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid \
         WHERE t.tgrelid = ANY($1) AND NOT t.tgisinternal AND t.tgenabled <> 'O' ORDER BY c.relname, t.tgname";
    objects.extend(read_objects(client, PG_TRIGGER, "trigger", switches, &[&oids]).await?);
    for relation in taken {
        objects.extend(relation.security.iter().map(|word| Object {
            key: relation.key(),
            part: "security",
            name: relation.name.clone(),
            statement: format!(
                "ALTER TABLE {} {word} ROW LEVEL SECURITY",
                quote(&relation.name)
            ),
        }));
    }
    // WHY only the ones for everybody: the others name roles, which the server of the copy may not have; without its
    // policy a row is seen by fewer users, never by more (note_policies)
    let policies = "SELECT p.oid, p.polname::text, format('CREATE POLICY %I ON %I AS %s FOR %s%s%s', p.polname, c.relname, \
                CASE WHEN p.polpermissive THEN 'PERMISSIVE' ELSE 'RESTRICTIVE' END, \
                CASE p.polcmd WHEN 'r' THEN 'SELECT' WHEN 'a' THEN 'INSERT' WHEN 'w' THEN 'UPDATE' WHEN 'd' THEN 'DELETE' \
                     ELSE 'ALL' END, \
                ' USING (' || pg_get_expr(p.polqual, p.polrelid) || ')', \
                ' WITH CHECK (' || pg_get_expr(p.polwithcheck, p.polrelid) || ')') \
         FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid \
         WHERE p.polrelid = ANY($1) AND p.polroles = '{0}' ORDER BY c.relname, p.polname";
    objects.extend(read_objects(client, PG_POLICY, "policy", policies, &[&oids]).await?);
    Ok(objects)
}

async fn note_policies(
    client: &Client,
    taken: &[&Relation],
    notes: &mut Vec<String>,
) -> DbResult<()> {
    let oids: Vec<u32> = taken.iter().map(|relation| relation.oid).collect();
    let rows = query(
        client,
        "SELECT format('%s of %s', p.polname, c.relname) FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid \
         WHERE p.polrelid = ANY($1) AND p.polroles <> '{0}' ORDER BY c.relname, p.polname",
        &[&oids],
    )
    .await?;
    let names: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
    if !names.is_empty() {
        notes.push(format!(
            "Not in the file: the policies {}, which name roles of this server. Their tables keep the security of the rows \
             on: until the policies are made, only the owner sees the rows.",
            list_names(&names)
        ));
    }
    Ok(())
}

const PG_STATISTIC_EXT: u32 = 3381;
const PG_REWRITE: u32 = 2618;
const PG_TRIGGER: u32 = 2620;
const PG_POLICY: u32 = 3256;

/// The sequence of a serial column belongs to it: dropped with it
fn owned_sequences(tables: &[Table]) -> Vec<Object> {
    let mut objects = Vec::new();
    for table in tables {
        for sequence in table
            .sequences
            .iter()
            .filter(|sequence| sequence.is_serial())
        {
            if sequence.schema != table.info.database {
                continue;
            }
            objects.push(Object {
                key: (PG_CLASS, sequence.oid),
                part: "owner",
                name: sequence.name.clone(),
                statement: format!(
                    "ALTER SEQUENCE {} OWNED BY {}.{}",
                    quote(&sequence.name),
                    quote(&table.info.table),
                    quote(&sequence.column)
                ),
            });
        }
    }
    objects
}

/// The constraints of the tables a statement of its own adds: condition is on pg_constraint n and its table c. WHY
/// none that comes from a parent: it is made with the one of the parent
async fn read_constraints(
    client: &Client,
    part: &'static str,
    condition: &str,
    tables: &[u32],
) -> DbResult<Vec<Object>> {
    let sql = format!(
        "SELECT n.oid, format('%s of %s', n.conname, c.relname), \
                format('ALTER TABLE %I ADD CONSTRAINT %I %s', c.relname, n.conname, pg_get_constraintdef(n.oid, true)) \
         FROM pg_constraint n JOIN pg_class c ON c.oid = n.conrelid \
         WHERE n.conrelid = ANY($1) AND n.conparentid = 0 AND n.coninhcount = 0 AND {condition} \
         ORDER BY c.relname, n.conname"
    );
    read_objects(client, PG_CONSTRAINT, part, &sql, &[&tables]).await
}

async fn read_comments(client: &Client, schema: &Schema) -> DbResult<Vec<(String, String)>> {
    let keys: Vec<Key> = schema.keys().collect();
    let (classes, oids) = halves(&keys);
    let rows = query(
        client,
        "WITH written AS (SELECT DISTINCT classid, objid FROM unnest($1::oid[], $2::oid[]) AS w(classid, objid)), \
         named AS ( \
            SELECT w.classid, w.objid, o.relname::text AS name, CASE o.relkind WHEN 'v' THEN 'VIEW' \
                   WHEN 'm' THEN 'MATERIALIZED VIEW' WHEN 'S' THEN 'SEQUENCE' WHEN 'i' THEN 'INDEX' WHEN 'I' THEN 'INDEX' \
                   ELSE 'TABLE' END || format(' %I', o.relname) AS target \
            FROM written w JOIN pg_class o ON o.oid = w.objid WHERE w.classid = 'pg_class'::regclass \
            UNION ALL SELECT w.classid, w.objid, t.typname::text, \
                   CASE t.typtype WHEN 'd' THEN 'DOMAIN' ELSE 'TYPE' END || format(' %I', t.typname) \
            FROM written w JOIN pg_type t ON t.oid = w.objid WHERE w.classid = 'pg_type'::regclass \
            UNION ALL SELECT w.classid, w.objid, p.proname::text, \
                   format('ROUTINE %I(%s)', p.proname, pg_get_function_identity_arguments(p.oid)) \
            FROM written w JOIN pg_proc p ON p.oid = w.objid WHERE w.classid = 'pg_proc'::regclass \
            UNION ALL SELECT n.tableoid, n.oid, n.conname::text, format('CONSTRAINT %I ON %I', n.conname, c.relname) \
            FROM pg_constraint n JOIN pg_class c ON c.oid = n.conrelid \
            WHERE (n.contype = 'f' AND EXISTS (SELECT 1 FROM written w WHERE w.classid = n.tableoid AND w.objid = n.oid)) \
                  OR (n.contype <> 'f' AND EXISTS (SELECT 1 FROM written w WHERE w.classid = c.tableoid AND w.objid = c.oid)) \
            UNION ALL SELECT w.classid, w.objid, t.tgname::text, format('TRIGGER %I ON %I', t.tgname, c.relname) \
            FROM written w JOIN pg_trigger t ON t.oid = w.objid JOIN pg_class c ON c.oid = t.tgrelid \
            WHERE w.classid = 'pg_trigger'::regclass) \
         SELECT n.name, format('COMMENT ON %s IS %L', n.target, d.description), 0 AS place FROM named n \
         JOIN pg_description d ON d.classoid = n.classid AND d.objoid = n.objid AND d.objsubid = 0 \
         UNION ALL SELECT format('%s.%s', c.relname, a.attname), \
                format('COMMENT ON COLUMN %I.%I IS %L', c.relname, a.attname, d.description), a.attnum::int \
         FROM written w JOIN pg_class c ON c.oid = w.objid AND w.classid = 'pg_class'::regclass \
              AND c.relkind IN ('r', 'p', 'v', 'm') \
         JOIN pg_description d ON d.classoid = w.classid AND d.objoid = w.objid AND d.objsubid > 0 \
         JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = d.objsubid \
         ORDER BY 1, 3, 2",
        &[&classes, &oids],
    )
    .await?;
    Ok(rows.iter().map(|row| (row.get(0), row.get(1))).collect())
}

// *** THE ROWS AND THE NUMBERS

async fn write_table(conn: &Conn, table: &Table, file: &mut DumpWriter<'_>) -> DbResult<u64> {
    let columns = export_columns(&table.info, ExportFormat::Sql);
    let names = SqlNames {
        table: quote(&table.info.table),
        columns: quoted_names(&columns),
        source: table.info.table.clone(),
        dialect: SqlDialect::Postgres,
        overrides_identity: table.sequences.iter().any(OwnSequence::is_always),
        structure: String::new(),
        after_rows: String::new(),
    };
    let select = make_dump_sql(&table.info, &columns, table.is_parent);
    write_dump_rows(conn, &select, &columns, names, file).await
}

/// The next numbers of the columns and of the other sequences. WHY only with the rows: a table without rows begins at
/// its first number
async fn write_numbers(
    client: &Client,
    schema: &Schema,
    content: DumpContent,
    file: &mut DumpWriter<'_>,
) -> DbResult<()> {
    if content != DumpContent::All {
        return Ok(());
    }
    for table in &schema.tables {
        let name = &table.info.table;
        for statement in read_numbers(client, &quote(name), &table.sequences).await? {
            file.statement("number", name, &statement)?;
        }
    }
    for sequence in &schema.sequences {
        if let Some(statement) = sequence.read_number(client).await? {
            file.statement("number", &sequence.name, &statement)?;
        }
    }
    Ok(())
}
