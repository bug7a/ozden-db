// Bismillah
//
// common/cable.rs - Ozden DB v0.4
// THE NETWORK OF A TEST: a port of 127.0.0.1 whose connections go on to the test server, cut and mended by the test.
// A session is lost by a KILL too, but only here its new connection can not open at the first try, and only here a
// COMMIT loses its answer.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::AbortHandle;

/// The word of the two protocols when a driver ends its transaction (no TLS on the test servers)
const COMMIT: &[u8] = b"COMMIT";

/// Where the next COMMIT of a connection meets the cut
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq)]
pub enum CutAt {
    /// The server never gets it: the transaction is taken back
    BeforeCommit,
    /// The server does it, and its answer does not come
    AfterCommit,
}

#[derive(Default)]
struct Wires {
    is_cut: bool,
    links: Vec<AbortHandle>,
    /// The cut that waits for a COMMIT, and whether the cable stays cut after it
    at_commit: Option<(CutAt, bool)>,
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
                    let link = tokio::spawn(carry(near, server.clone(), held.clone()));
                    wires.links.push(link.abort_handle());
                }
            }
        });
        Self { port, wires }
    }

    /// Every connection ends, and a new one is closed at once
    #[allow(dead_code)]
    pub fn cut(&self) {
        cut_wires(&mut self.wires.lock().unwrap(), true);
    }

    /// The next COMMIT cuts every connection; stays_cut: until mend(), else a new connection opens at once
    #[allow(dead_code)]
    pub fn cut_at_commit(&self, at: CutAt, stays_cut: bool) {
        self.wires.lock().unwrap().at_commit = Some((at, stays_cut));
    }

    #[allow(dead_code)]
    pub fn mend(&self) {
        let mut wires = self.wires.lock().unwrap();
        wires.is_cut = false;
        wires.at_commit = None;
    }
}

fn cut_wires(wires: &mut Wires, stays_cut: bool) {
    wires.is_cut = stays_cut;
    wires.links.drain(..).for_each(|link| link.abort());
}

async fn carry(near: TcpStream, server: String, wires: Arc<Mutex<Wires>>) {
    let Ok(far) = TcpStream::connect(server).await else {
        return;
    };
    let (mut near_out, mut near_in) = near.into_split();
    let (mut far_out, mut far_in) = far.into_split();
    let answers = async { tokio::io::copy(&mut far_out, &mut near_in).await };
    let asks = async {
        let mut bytes = vec![0; 64 * 1024];
        loop {
            let size = near_out.read(&mut bytes).await.unwrap_or(0);
            if size == 0 {
                return None;
            }
            let sent = &bytes[..size];
            let is_commit = sent.windows(COMMIT.len()).any(|word| word == COMMIT);
            let cut = match is_commit {
                true => wires.lock().unwrap().at_commit.take(),
                false => None,
            };
            if cut.is_some() {
                return cut.map(|(at, stays_cut)| (at, stays_cut, sent.to_vec()));
            }
            if far_in.write_all(sent).await.is_err() {
                return None;
            }
        }
    };
    let cut = tokio::select! {
        _ = answers => None,
        cut = asks => cut,
    };
    let Some((at, stays_cut, sent)) = cut else {
        return;
    };
    if at == CutAt::AfterCommit {
        let _ = far_in.write_all(&sent).await;
        let _ = far_out.read(&mut [0; 1024]).await;
    }
    cut_wires(&mut wires.lock().unwrap(), stays_cut);
}
