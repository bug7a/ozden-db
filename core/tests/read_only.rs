// Bismillah
//
// read_only.rs - Ozden DB v0.4
// A read-only connection to MySQL (the test server of the project): nothing writes through it. The same for SQLite
// and PostgreSQL is in sqlite.rs and postgres.rs (common/locked.rs holds what every kind must do).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;
#[path = "common/locked.rs"]
mod locked;

use common::{open, run_safely, safety_table, settings, SAFETY_DATABASE};
use ozden_db_core::{connect, ConnectionSettings, Secrets, SshTrust};

#[tokio::test]
async fn nothing_writes_through_a_read_only_connection() {
    let free = open().await;
    safety_table(free.as_ref(), "kept", "InnoDB").await;
    let made = run_safely(
        free.as_ref(),
        "DROP FUNCTION IF EXISTS kept_writes;
         DELIMITER //
         CREATE FUNCTION kept_writes() RETURNS INT DETERMINISTIC MODIFIES SQL DATA
         BEGIN UPDATE kept SET n = 0 WHERE id = 1; RETURN 1; END//
         DELIMITER ;",
    )
    .await;
    assert_eq!(made.error, None);

    let only_reads = ConnectionSettings {
        read_only: true,
        ..settings()
    };
    let driver = connect(&only_reads, &Secrets::default(), &SshTrust::default())
        .await
        .expect("the connection opens");
    let writes = [
        // (the server refuses it: the statement itself is a SELECT)
        "SELECT kept_writes()",
        "SET SESSION TRANSACTION READ WRITE; DELETE FROM kept",
        "START TRANSACTION READ WRITE; SELECT kept_writes(); COMMIT",
        "CALL anything()",
        "PREPARE s FROM 'DELETE FROM kept'; EXECUTE s",
        "/*!40000 DELETE FROM kept */",
        "SELECT 1 /*! ; SET SESSION TRANSACTION READ WRITE ; DELETE FROM kept */",
        "TRUNCATE kept",
        "SET GLOBAL max_connections = 151",
    ];
    locked::check(free.as_ref(), driver.as_ref(), SAFETY_DATABASE, &writes).await;
    driver.close().await;
    free.close().await;
}
