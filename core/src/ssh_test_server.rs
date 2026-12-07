// Bismillah
//
// ssh_test_server.rs - Ozden DB v0.2
// A SMALL SSH SERVER FOR THE CHECKS ONLY (the tests of tunnel.rs, and the window check of the app with the feature
// test-ssh-server): one user, a password or a key, and the direct-tcpip channels a tunnel opens, to 127.0.0.1 only.
// It listens on a free port of 127.0.0.1 while its TestSshServer lives. Never in the app a person uses.
// TestSshAgent (Unix): an SSH agent of the checks on a socket file of their own, holding the keys they give it; the
// agent of the person and their keys are never touched.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, PrivateKey, PublicKey};
use russh::server::{self, Auth, ChannelOpenHandle, Msg, Server as _, Session, VerifiedPublicKey};
use russh::{Channel, ChannelOpenFailure};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

pub const USER: &str = "tester";
pub const PASSWORD: &str = "test-only";
// WHY only this host: the server of a check must not open a way to another computer
const ALLOWED_TARGETS: &[&str] = &["127.0.0.1", "localhost"];

pub struct TestSshServer {
    pub port: u16,
    /// The key the server shows (its fingerprint is what the person is asked to accept)
    pub host_key: PublicKey,
    client_key: PrivateKey,
    task: JoinHandle<()>,
}

impl TestSshServer {
    pub async fn start() -> std::io::Result<Self> {
        let host_key = new_key()?;
        let client_key = new_key()?;
        let config = Arc::new(server::Config {
            keys: vec![host_key.clone()],
            // WHY short: a wrong password of a test must not wait the 1 s of a real server
            auth_rejection_time: Duration::from_millis(10),
            auth_rejection_time_initial: Some(Duration::ZERO),
            ..Default::default()
        });
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let mut server = TestServer {
            client_key: client_key.public_key().clone(),
        };
        let task = tokio::spawn(async move {
            let _ = server.run_on_socket(config, &listener).await;
        });
        Ok(Self {
            port,
            host_key: host_key.public_key().clone(),
            client_key,
            task,
        })
    }

    /// The key the server accepts for its user (an agent of a check holds it)
    pub fn client_key(&self) -> &PrivateKey {
        &self.client_key
    }

    /// Writes the key of the user to a file (the format of OpenSSH), with a passphrase or without
    pub fn write_client_key(&self, path: &Path, passphrase: Option<&str>) -> std::io::Result<()> {
        let key = match passphrase {
            Some(passphrase) => self
                .client_key
                .encrypt(&mut rand::rng(), passphrase)
                .map_err(std::io::Error::other)?,
            None => self.client_key.clone(),
        };
        let text = key
            .to_openssh(LineEnding::LF)
            .map_err(std::io::Error::other)?;
        std::fs::write(path, text.as_bytes())
    }
}

impl Drop for TestSshServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// A new Ed25519 key
pub fn new_key() -> std::io::Result<PrivateKey> {
    PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).map_err(std::io::Error::other)
}

/// An SSH agent of a check, alive while it lives
#[cfg(unix)]
pub struct TestSshAgent {
    task: JoinHandle<()>,
}

#[cfg(unix)]
impl TestSshAgent {
    /// Listens on the socket file `socket` (its folder must exist), holding these keys
    pub async fn start(socket: &Path, keys: &[PrivateKey]) -> std::io::Result<Self> {
        let listener = tokio::net::UnixListener::bind(socket)?;
        // WHY a stream: serve() of russh takes the connections as a stream
        let connections = Box::pin(futures::stream::unfold(listener, |listener| async move {
            let next = listener.accept().await.map(|(stream, _)| stream);
            Some((next, listener))
        }));
        let task = tokio::spawn(async move {
            let _ = russh::keys::agent::server::serve(connections, ()).await;
        });
        let stream = tokio::net::UnixStream::connect(socket).await?;
        let mut client = russh::keys::agent::client::AgentClient::connect(stream);
        for key in keys {
            client
                .add_identity(key, &[])
                .await
                .map_err(std::io::Error::other)?;
        }
        Ok(Self { task })
    }
}

#[cfg(unix)]
impl Drop for TestSshAgent {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Clone)]
struct TestServer {
    client_key: PublicKey,
}

impl server::Server for TestServer {
    type Handler = Self;

    fn new_client(&mut self, _: Option<SocketAddr>) -> Self {
        self.clone()
    }
}

impl server::Handler for TestServer {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        if user == USER && password == PASSWORD {
            return Ok(Auth::Accept);
        }
        Ok(Auth::reject())
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if user == USER && *key.public_key == self.client_key {
            return Ok(Auth::Accept);
        }
        Ok(Auth::reject())
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host_to_connect: &str,
        port_to_connect: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        let port = u16::try_from(port_to_connect).unwrap_or(0);
        let target = if ALLOWED_TARGETS.contains(&host_to_connect) {
            TcpStream::connect((host_to_connect, port)).await.ok()
        } else {
            None
        };
        let Some(mut target) = target else {
            reply.reject(ChannelOpenFailure::ConnectFailed).await;
            return Ok(());
        };
        reply.accept().await;
        tokio::spawn(async move {
            let mut stream = channel.into_stream();
            let _ = tokio::io::copy_bidirectional(&mut stream, &mut target).await;
        });
        Ok(())
    }
}
