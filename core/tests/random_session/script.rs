// Bismillah
//
// random_session/script.rs - Ozden DB v0.4
// WHAT A PERSON MAY WRITE INTO AN SQL TAB, by chance: a new sort of statement gets its line in one of the lists below. No
// statement here waits for another session (a lock would stop the test), and none changes the session beyond its end.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::maker::Rng;

/// The tables another connection looks at; "made" is there only when a script makes it
pub const TABLES: &[&str] = &["people", "notes", "made"];

const IDS: usize = 30;
const MOST_STATEMENTS: usize = 5;

/// Texts that end a statement too early when they are read wrong
const WORDS: &[&str] = &[
    "Ada",
    "",
    "a;b",
    "it''s; COMMIT",
    "-- no comment",
    "/* none",
    "*/ ;",
    "\"",
    "`;`",
    "$$;$$",
    "Zoë 😀",
    "#;",
    "E''",
    "BEGIN; ROLLBACK;",
    "\n;\n",
    "end;",
];

const JOINTS: &[&str] = &[
    "; ",
    ";\n",
    ";",
    " ;\n\n",
    ";\n-- a note; COMMIT;\n",
    "; /* ROLLBACK; */ ",
    ";;\n",
    ";\n/* it's */\n",
];

pub struct Script {
    /// As the person writes it
    pub text: String,
    pub statements: Vec<String>,
}

pub fn tables(kind: &str) -> String {
    let engine = if kind == "mysql" {
        " ENGINE=InnoDB"
    } else {
        ""
    };
    format!(
        "CREATE TABLE people (id INTEGER NOT NULL PRIMARY KEY, n INTEGER, name VARCHAR(60), UNIQUE (n)){engine}; \
         CREATE TABLE notes (id INTEGER NOT NULL PRIMARY KEY, person INTEGER, note VARCHAR(60), \
         FOREIGN KEY (person) REFERENCES people (id) ON DELETE CASCADE){engine}; \
         INSERT INTO people VALUES (1, 10, 'Ada'), (2, 20, NULL), (3, NULL, 'Can'), (4, 40, 'Ece'); \
         INSERT INTO notes VALUES (1, 1, 'first'), (2, 1, 'second'), (3, 4, NULL)"
    )
}

/// Whether the count of its rows means something (of the others a library may tell an old one)
pub fn counts_rows(statement: &str) -> bool {
    ["INSERT", "UPDATE", "DELETE", "REPLACE"]
        .iter()
        .any(|word| statement.starts_with(word))
}

pub fn is_commit(statement: &str) -> bool {
    statement.starts_with("COMMIT") || statement == "END"
}

pub struct Writer<'a> {
    kind: &'a str,
    rng: &'a mut Rng,
}

impl<'a> Writer<'a> {
    pub fn new(kind: &'a str, rng: &'a mut Rng) -> Self {
        Self { kind, rng }
    }

    pub fn script(&mut self) -> Script {
        let count = 1 + self.rng.below(MOST_STATEMENTS);
        let mut text = String::new();
        let mut statements = Vec::new();
        for place in 0..count {
            let statement = self.statement();
            if place > 0 {
                text.push_str(self.rng.pick(JOINTS));
            }
            text.push_str(&statement);
            statements.push(statement);
        }
        if self.rng.chance(50) {
            text.push_str(
                self.rng
                    .pick(&[";", ";\n", " ;  -- the end", ";\n\n/* the end; */"]),
            );
        }
        Script { text, statements }
    }

    fn statement(&mut self) -> String {
        match self.rng.below(100) {
            0..=29 => self.change_of_rows(),
            30..=44 => self.look(),
            45..=69 => self.transaction(),
            70..=84 => self.own(),
            85..=91 => self.structure(),
            92..=95 => self.savepoint(),
            _ => self.mistake(),
        }
    }

    fn id(&mut self) -> usize {
        1 + self.rng.below(IDS)
    }

    fn word(&mut self) -> String {
        match self.rng.below(6) {
            0 => "NULL".to_string(),
            _ => format!("'{}'", self.rng.pick(WORDS)),
        }
    }

    fn row(&mut self) -> String {
        let (id, n, word) = (self.id(), self.id() * 10, self.word());
        format!("({id}, {n}, {word})")
    }

    fn change_of_rows(&mut self) -> String {
        let (id, other, word) = (self.id(), self.id(), self.word());
        match self.rng.below(9) {
            0 | 1 => format!("INSERT INTO people VALUES {}", self.row()),
            2 => format!("INSERT INTO people VALUES {}, {}", self.row(), self.row()),
            3 => format!("INSERT INTO notes (id, person, note) VALUES ({id}, {other}, {word})"),
            4 => format!("UPDATE people SET name = {word} WHERE id = {id}"),
            5 => format!("UPDATE people SET n = n + 1000 WHERE id > {id}"),
            6 => format!("DELETE FROM people WHERE id = {id}"),
            7 => format!("DELETE FROM notes WHERE person = {id} OR note = {word}"),
            _ => format!("UPDATE notes SET note = {word}"),
        }
    }

    fn look(&mut self) -> String {
        let (id, word) = (self.id(), self.word());
        match self.rng.below(6) {
            0 => "SELECT * FROM people ORDER BY id".to_string(),
            1 => "SELECT COUNT(*), SUM(n) FROM people".to_string(),
            2 => format!("SELECT {word}, {id}, NULL"),
            3 => "SELECT p.id, p.name, t.id, t.note FROM people p JOIN notes t ON t.person = p.id ORDER BY t.id".to_string(),
            4 => format!("SELECT name FROM people WHERE id = {id}"),
            _ => "SELECT id AS a, id AS a FROM notes ORDER BY id".to_string(),
        }
    }

    fn transaction(&mut self) -> String {
        let begins: &[&str] = match self.kind {
            "mysql" => &[
                "BEGIN",
                "START TRANSACTION",
                "start transaction",
                "START TRANSACTION WITH CONSISTENT SNAPSHOT",
                "begin work",
            ],
            "postgres" => &[
                "BEGIN",
                "START TRANSACTION",
                "begin",
                "BEGIN ISOLATION LEVEL REPEATABLE READ",
                "BEGIN WORK",
            ],
            _ => &[
                "BEGIN",
                "BEGIN IMMEDIATE",
                "begin transaction",
                "BEGIN DEFERRED",
            ],
        };
        let ends: &[&str] = match self.kind {
            "mysql" => &[
                "COMMIT",
                "ROLLBACK",
                "commit work",
                "ROLLBACK",
                "COMMIT AND CHAIN",
                "ROLLBACK AND CHAIN",
            ],
            "postgres" => &[
                "COMMIT",
                "ROLLBACK",
                "END",
                "ABORT",
                "COMMIT AND CHAIN",
                "ROLLBACK AND CHAIN",
            ],
            _ => &["COMMIT", "ROLLBACK", "END", "end transaction"],
        };
        let list = if self.rng.chance(55) { begins } else { ends };
        self.rng.pick(list).to_string()
    }

    fn savepoint(&mut self) -> String {
        self.rng
            .pick(&[
                "SAVEPOINT s",
                "SAVEPOINT s",
                "ROLLBACK TO SAVEPOINT s",
                "RELEASE SAVEPOINT s",
            ])
            .to_string()
    }

    fn structure(&mut self) -> String {
        let engine = if self.kind == "mysql" {
            " ENGINE=InnoDB"
        } else {
            ""
        };
        match self.rng.below(5) {
            0 | 1 => {
                format!("CREATE TABLE made (id INTEGER PRIMARY KEY, note VARCHAR(60)){engine}")
            }
            2 => "INSERT INTO made SELECT id, name FROM people WHERE id < 10".to_string(),
            3 => "DROP TABLE IF EXISTS made".to_string(),
            _ => "CREATE INDEX made_note ON made (note)".to_string(),
        }
    }

    fn mistake(&mut self) -> String {
        self.rng
            .pick(&[
                "SELEC 1",
                "SELECT * FROM nobody",
                "INSERT INTO people VALUES (1, 1, 'again'), (1, 2, 'again')",
                "INSERT INTO notes VALUES (900, 900, 'no such person')",
                "UPDATE people SET id = NULL WHERE id = 1",
            ])
            .to_string()
    }

    /// What only this kind has
    fn own(&mut self) -> String {
        let (id, word, row) = (self.id(), self.word(), self.row());
        match (self.kind, self.rng.below(6)) {
            ("mysql", 0) => "SET autocommit = 0".to_string(),
            ("mysql", 1) => "SET autocommit = 1".to_string(),
            ("mysql", 2) => format!("REPLACE INTO people VALUES {row}"),
            ("mysql", 3) => format!("INSERT INTO people VALUES {row} ON DUPLICATE KEY UPDATE name = {word}"),
            ("mysql", 4) => format!("SET @a = {word}"),
            ("mysql", _) => "SELECT @a, @@autocommit".to_string(),
            ("postgres", 0) => format!("DO $$ BEGIN UPDATE people SET name = 'x;' WHERE id = {id}; END; $$"),
            ("postgres", 1) => format!("WITH gone AS (DELETE FROM people WHERE id = {id} RETURNING id) SELECT * FROM gone"),
            ("postgres", 2) => format!("INSERT INTO people VALUES {row} ON CONFLICT DO NOTHING"),
            ("postgres", 3) => format!("UPDATE people SET name = {word} WHERE id = {id} RETURNING id, name"),
            ("postgres", 4) => "TRUNCATE notes".to_string(),
            ("postgres", _) => format!("SELECT $q$a;{id}$q$, E'it\\'s;'"),
            (_, 0) => format!("INSERT OR ROLLBACK INTO people VALUES {row}"),
            (_, 1) => format!("INSERT OR REPLACE INTO people VALUES {row}"),
            (_, 2) => format!("INSERT INTO people VALUES {row} ON CONFLICT DO NOTHING"),
            (_, 3) => format!("UPDATE people SET name = {word} WHERE id = {id} RETURNING id, name"),
            (_, 4) => format!("INSERT OR FAIL INTO people VALUES (77, 77, 'kept'), {row}"),
            (_, _) => "CREATE TRIGGER IF NOT EXISTS made_by AFTER INSERT ON people BEGIN UPDATE people SET name = 'by; it' WHERE id = NEW.id AND name = ''; END".to_string(),
        }
    }
}
