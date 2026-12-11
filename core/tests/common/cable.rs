// Bismillah
//
// common/cable.rs - Ozden DB v0.4
// THE NETWORK OF A TEST: a port of 127.0.0.1 whose connections go on to the test server, cut and mended by the test.
// A session is lost by a KILL too, but only here its new connection can not open at the first try.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::AbortHandle;

#[derive(Default)]
struct Wires {
    is_cut: bool,
    links: Vec<AbortHandle>,
}

pub struct Cable {
    pub port: u16,
    wires: Arc<Mutex<Wires>>,
}

impl Cable {
    /// server: "host:port"
    pub async fn to(server: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let wires: Arc<Mutex<Wires>> = Arc::default();
        let held = wires.clone();
        tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                let mut wires = held.lock().unwrap();
                if !wires.is_cut {
                    let link = tokio::spawn(carry(near, server.clone()));
                    wires.links.push(link.abort_handle());
                }
            }
        });
        Self { port, wires }
    }

    /// Every connection ends, and a new one is closed at once
    pub fn cut(&self) {
        let mut wires = self.wires.lock().unwrap();
        wires.is_cut = true;
        wires.links.drain(..).for_each(|link| link.abort());
    }

    pub fn mend(&self) {
        self.wires.lock().unwrap().is_cut = false;
    }
}

async fn carry(mut near: TcpStream, server: String) {
    if let Ok(mut far) = TcpStream::connect(server).await {
        let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
    }
}
