// Bismillah
//
// random_stops/wire.rs - Ozden DB v0.4
// A LATE WIRE between the app and the test server: each new connection waits a while before it goes on, as over a network.
// The cancel of a Stop is a new connection (the KILL of MySQL, the cancel request of PostgreSQL), so the stops of two tabs
// land in an order nobody chose, and what the first one frees may run before the second one lands.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::maker::Rng;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// How late a new connection may be, in ms
const LATE_MS: [u64; 6] = [0, 0, 1, 3, 8, 20];
/// The delays of a seed are not the numbers of its plan
const SEED_SHIFT: u64 = 1_000_003;

pub struct LateWire {
    /// The port of 127.0.0.1 the app connects to
    pub port: u16,
    chance: Arc<Mutex<Rng>>,
    accepting: JoinHandle<()>,
}

impl LateWire {
    /// server: "host:port" of the test server
    pub async fn to(server: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let chance = Arc::new(Mutex::new(Rng::new(0)));
        let picks = chance.clone();
        let accepting = tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                let late = *picks.lock().unwrap().pick(&LATE_MS);
                tokio::spawn(carry(near, server.clone(), Duration::from_millis(late)));
            }
        });
        Self {
            port,
            chance,
            accepting,
        }
    }

    /// The delays of the next connections come from the seed
    pub fn reseed(&self, seed: u64) {
        *self.chance.lock().unwrap() = Rng::new(seed + SEED_SHIFT);
    }
}

impl Drop for LateWire {
    fn drop(&mut self) {
        self.accepting.abort();
    }
}

async fn carry(mut near: TcpStream, server: String, late: Duration) {
    tokio::time::sleep(late).await;
    let Ok(mut far) = TcpStream::connect(server).await else {
        return;
    };
    let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
}
