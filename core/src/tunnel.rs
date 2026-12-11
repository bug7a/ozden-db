// Bismillah
//
// tunnel.rs - Ozden DB v0.2
// THE SSH TUNNEL: a database server that only an SSH server can reach. The tunnel listens on a free port of
// 127.0.0.1, and every connection the driver opens there goes through the SSH session to the host and the port of
// the database (a direct-tcpip channel, as "ssh -L"). The key of the SSH server is checked before anything is sent:
// ~/.ssh/known_hosts and the keys the person accepted in the app; an unknown key is asked to the person (the error
// UNKNOWN_HOST_KEY), a changed key is refused. The user logs in with a password, a key file, or the keys of the SSH
// agent of the computer (SSH_AUTH_SOCK; on Windows the OpenSSH agent, then Pageant): the agent signs, the app never
// sees the key. A session that is lost (a network that went away and came back) is logged in again, with the same
// check of the key, when the next connection of the driver comes.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{DbResult, SshSettings};
use russh::client::{self, Handle, Msg};
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::agent::AgentIdentity;
use russh::keys::PublicKeyOrCertificate;
use russh::keys::{self, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey};
use russh::Channel;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::JoinHandle;

#[cfg(test)]
#[path = "../tests/common/cable.rs"]
mod cable;

/// The start of the error of a key the app does not know: "SSH_UNKNOWN_HOST_KEY <fingerprint> <algorithm>". The page
/// shows the fingerprint to the person and connects again with it in SshTrust::accepted.
pub const UNKNOWN_HOST_KEY: &str = "SSH_UNKNOWN_HOST_KEY";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
// WHY a keepalive: a router may forget a quiet connection; the open tabs of the app keep theirs for hours
const KEEPALIVE: Duration = Duration::from_secs(30);
const LOCAL_HOST: &str = "127.0.0.1";
// The pipe of the OpenSSH agent of Windows (its service "OpenSSH Authentication Agent" is off by default)
#[cfg(windows)]
const OPENSSH_AGENT_PIPE: &str = r"\\.\pipe\openssh-ssh-agent";

// WHY a box: on Windows the agent is a pipe or Pageant, two kinds of stream
type Agent = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

/// What decides that the key of an SSH server is trusted
#[derive(Clone, Debug, Default)]
pub struct SshTrust {
    /// The keys the person accepted in the app (the format of known_hosts; None: only ~/.ssh/known_hosts)
    pub known_hosts_file: Option<PathBuf>,
    /// The fingerprint the person accepted just now ("SHA256:..."): it is written to known_hosts_file
    pub accepted: Option<String>,
}

/// An open tunnel: while it lives, 127.0.0.1:local_port() reaches the database through the SSH server
pub struct Tunnel {
    local_port: u16,
    listener_task: JoinHandle<()>,
}

impl Tunnel {
    /// Connects to the SSH server, checks its key, logs in (secret: the password of the user, or the passphrase of
    /// the key file; none with the SSH agent) and checks that the server reaches target_host:target_port
    pub async fn open(
        ssh: &SshSettings,
        secret: Option<String>,
        trust: &SshTrust,
        target_host: &str,
        target_port: u16,
    ) -> DbResult<Self> {
        let login = Login {
            ssh: ssh.clone(),
            secret,
            trust: trust.clone(),
        };
        let session = login.session().await?;
        check_target(&session, target_host, target_port).await?;
        let listener = TcpListener::bind((LOCAL_HOST, 0))
            .await
            .map_err(|error| format!("The tunnel could not listen on {LOCAL_HOST}: {error}"))?;
        let local_port = listener
            .local_addr()
            .map_err(|error| format!("The tunnel: {error}"))?
            .port();
        let listener_task = tokio::spawn(forward_all(
            listener,
            session,
            login,
            target_host.to_string(),
            target_port,
        ));
        Ok(Self {
            local_port,
            listener_task,
        })
    }

    pub fn local_port(&self) -> u16 {
        self.local_port
    }
}

/// What logs the tunnel in again after its session was lost. WHY the secret: the driver opens its connections again by
/// itself (its password is kept the same way, in memory, while the connection is open); never written anywhere
struct Login {
    ssh: SshSettings,
    secret: Option<String>,
    trust: SshTrust,
}

impl Login {
    async fn session(&self) -> DbResult<Handle<KeyChecker>> {
        let mut session = connect_session(&self.ssh, &self.trust).await?;
        authenticate(&mut session, &self.ssh, self.secret.clone()).await?;
        Ok(session)
    }
}

// WHY only the listener: a connection that goes through the tunnel keeps the session until the driver closes it
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.listener_task.abort();
    }
}

/// Checks the key of the SSH server while the session starts
struct KeyChecker {
    host: String,
    port: u16,
    trust: SshTrust,
    /// Why the key was refused: the error connect_session gives
    refusal: Arc<Mutex<Option<String>>>,
}

impl client::Handler for KeyChecker {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let checked = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => {
                check_key(&self.host, self.port, key, &self.trust)
            }
            PublicKeyOrCertificate::Certificate(_) => Err(
                "The SSH server shows a certificate: Ozden DB checks only the keys of servers."
                    .to_string(),
            ),
        };
        let Err(reason) = checked else {
            return Ok(true);
        };
        if let Ok(mut refusal) = self.refusal.lock() {
            *refusal = Some(reason);
        }
        Ok(false)
    }
}

/// Ok: the key is in ~/.ssh/known_hosts or in the file of the app, or the person accepted it just now
fn check_key(host: &str, port: u16, key: &PublicKey, trust: &SshTrust) -> DbResult<()> {
    let mut files: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::home_dir() {
        files.push(home.join(".ssh").join("known_hosts"));
    }
    if let Some(file) = &trust.known_hosts_file {
        files.push(file.clone());
    }
    for file in &files {
        match keys::check_known_hosts_path(host, port, key, file) {
            Ok(true) => return Ok(()),
            Err(keys::Error::KeyChanged { line }) => {
                return Err(format!(
                    "The key of the SSH server {host}:{port} is not the one in {} (line {line}): someone may stand \
                     between you and the server. If the server really has a new key, remove that line, then connect \
                     again.",
                    file.display()
                ))
            }
            // WHY nothing for an error: a file that can not be read holds no key
            _ => {}
        }
    }
    let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
    if trust.accepted.as_deref() != Some(fingerprint.as_str()) {
        return Err(format!(
            "{UNKNOWN_HOST_KEY} {fingerprint} {}",
            key.algorithm()
        ));
    }
    if let Some(file) = &trust.known_hosts_file {
        keys::known_hosts::learn_known_hosts_path(host, port, key, file)
            .map_err(|error| format!("The key of the SSH server could not be kept: {error}"))?;
    }
    Ok(())
}

async fn connect_session(ssh: &SshSettings, trust: &SshTrust) -> DbResult<Handle<KeyChecker>> {
    let refusal = Arc::new(Mutex::new(None));
    let checker = KeyChecker {
        host: ssh.host.clone(),
        port: ssh.port,
        trust: trust.clone(),
        refusal: refusal.clone(),
    };
    let config = Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE),
        nodelay: true,
        ..Default::default()
    });
    let address = (ssh.host.as_str(), ssh.port);
    let connected =
        tokio::time::timeout(CONNECT_TIMEOUT, client::connect(config, address, checker)).await;
    match connected {
        Ok(Ok(session)) => Ok(session),
        Ok(Err(error)) => {
            let refused = refusal.lock().ok().and_then(|reason| reason.clone());
            Err(refused.unwrap_or_else(|| format!("SSH {}:{}: {error}", ssh.host, ssh.port)))
        }
        Err(_) => Err(format!(
            "The SSH server {}:{} did not answer in {} s.",
            ssh.host,
            ssh.port,
            CONNECT_TIMEOUT.as_secs()
        )),
    }
}

/// The keys of the SSH agent; else a password when there is no key file; else the key of the file (secret: its
/// passphrase, if it has one)
async fn authenticate(
    session: &mut Handle<KeyChecker>,
    ssh: &SshSettings,
    secret: Option<String>,
) -> DbResult<()> {
    if ssh.use_agent {
        let agent = connect_agent().await?;
        return log_in_with_agent(session, &ssh.user, agent).await;
    }
    let key_file = ssh.key_file.trim();
    let answer = if key_file.is_empty() {
        session
            .authenticate_password(ssh.user.as_str(), secret.unwrap_or_default())
            .await
    } else {
        let key = read_key(key_file, secret.as_deref())?;
        let hash = rsa_hash(session).await?;
        session
            .authenticate_publickey(
                ssh.user.as_str(),
                PrivateKeyWithHashAlg::new(Arc::new(key), hash),
            )
            .await
    };
    let answer = answer.map_err(|error| format!("SSH: {error}"))?;
    if answer.success() {
        return Ok(());
    }
    let what = if key_file.is_empty() {
        "the password"
    } else {
        "the key"
    };
    Err(format!(
        "The SSH server did not accept the user \"{}\" with {what}.",
        ssh.user
    ))
}

// The hash an RSA key signs with (None: the server did not say; the old SHA-1)
async fn rsa_hash(session: &Handle<KeyChecker>) -> DbResult<Option<HashAlg>> {
    let hash = session
        .best_supported_rsa_hash()
        .await
        .map_err(|error| format!("SSH: {error}"))?;
    Ok(hash.flatten())
}

/// The SSH agent of the computer: the socket SSH_AUTH_SOCK names (macOS, Linux)
#[cfg(unix)]
async fn connect_agent() -> DbResult<Agent> {
    match AgentClient::connect_env().await {
        Ok(agent) => Ok(agent.dynamic()),
        Err(error) => Err(agent_error(error)),
    }
}

/// The OpenSSH agent of Windows (its pipe, or the pipe SSH_AUTH_SOCK names), else Pageant
#[cfg(windows)]
async fn connect_agent() -> DbResult<Agent> {
    let pipe = std::env::var("SSH_AUTH_SOCK").unwrap_or_else(|_| OPENSSH_AGENT_PIPE.to_string());
    if let Ok(agent) = AgentClient::connect_named_pipe(&pipe).await {
        return Ok(agent.dynamic());
    }
    if let Ok(agent) = AgentClient::connect_pageant().await {
        return Ok(agent.dynamic());
    }
    Err("No SSH agent was found: start the service \"OpenSSH Authentication Agent\" (it is off by default on \
         Windows) and add a key with ssh-add, or start Pageant; or choose a key file."
        .to_string())
}

// What the person can do when the agent is not there
#[cfg(unix)]
fn agent_error(error: keys::Error) -> String {
    match error {
        keys::Error::EnvVar(_) => "No SSH agent was found: SSH_AUTH_SOCK is not set. Start ssh-agent and add a key \
                                   with ssh-add, or choose a key file."
            .to_string(),
        keys::Error::BadAuthSock => {
            "The SSH agent SSH_AUTH_SOCK names is not running: start it again, or choose a key file.".to_string()
        }
        other => format!("The SSH agent could not be reached: {other}"),
    }
}

/// Offers the keys of the agent one after the other, until the server accepts one (the agent signs)
async fn log_in_with_agent(
    session: &mut Handle<KeyChecker>,
    user: &str,
    mut agent: Agent,
) -> DbResult<()> {
    let identities = agent
        .request_identities()
        .await
        .map_err(|error| format!("The SSH agent: {error}"))?;
    if identities.is_empty() {
        return Err(
            "The SSH agent holds no key: add one with ssh-add, or choose a key file.".to_string(),
        );
    }
    let hash = rsa_hash(session).await?;
    for (tried, identity) in identities.iter().enumerate() {
        let answer = match identity {
            AgentIdentity::PublicKey { key, .. } => {
                session
                    .authenticate_publickey_with(user, key.clone(), hash, &mut agent)
                    .await
            }
            AgentIdentity::Certificate { certificate, .. } => {
                session
                    .authenticate_certificate_with(user, certificate.clone(), hash, &mut agent)
                    .await
            }
        };
        // WHY the count: a server stops after a few refused keys (MaxAuthTries of OpenSSH: 6)
        let answer = answer.map_err(|error| match tried {
            0 => format!("The SSH agent: {error}"),
            _ => format!(
                "The SSH server stopped after {tried} keys of the SSH agent ({error}): choose the key file of \
                 this server."
            ),
        })?;
        if answer.success() {
            return Ok(());
        }
    }
    Err(format!(
        "The SSH server did not accept the user \"{user}\" with the keys of the SSH agent ({}).",
        identities.len()
    ))
}

fn read_key(path: &str, passphrase: Option<&str>) -> DbResult<PrivateKey> {
    let path = expand_home(path);
    let passphrase = passphrase.filter(|text| !text.is_empty());
    keys::load_secret_key(&path, passphrase).map_err(|error| match error {
        keys::Error::KeyIsEncrypted => {
            "The key file has a passphrase: write it in the field of the passphrase.".to_string()
        }
        keys::Error::IO(error) => {
            format!("The key file {} could not be read: {error}", path.display())
        }
        other => format!("The key file {}: {other}", path.display()),
    })
}

// "~/.ssh/id_ed25519" as a person writes it
pub(crate) fn expand_home(path: &str) -> PathBuf {
    let home = std::env::home_dir();
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    }
}

// WHY a channel at once: without it, a database the SSH server can not reach would be only "a lost connection" later
async fn check_target(session: &Handle<KeyChecker>, host: &str, port: u16) -> DbResult<()> {
    let channel = session
        .channel_open_direct_tcpip(host, u32::from(port), LOCAL_HOST, 0)
        .await
        .map_err(|error| {
            format!("The SSH server could not reach the database server {host}:{port}: {error}")
        })?;
    let _ = channel.close().await;
    Ok(())
}

type LiveSession = Arc<AsyncMutex<Arc<Handle<KeyChecker>>>>;

async fn forward_all(
    listener: TcpListener,
    session: Handle<KeyChecker>,
    login: Login,
    host: String,
    port: u16,
) {
    let live: LiveSession = Arc::new(AsyncMutex::new(Arc::new(session)));
    let login = Arc::new(login);
    while let Ok((mut socket, origin)) = listener.accept().await {
        let live = live.clone();
        let login = login.clone();
        let host = host.clone();
        tokio::spawn(async move {
            let origin = (origin.ip().to_string(), u32::from(origin.port()));
            // WHY nothing to say: the socket closes, and the driver reports the lost connection
            let Some(channel) = open_channel(&live, &login, &host, port, &origin).await else {
                return;
            };
            let mut stream = channel.into_stream();
            let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
        });
    }
}

/// A channel to the database. A session that is closed, or gives no answer in CONNECT_TIMEOUT (a network that went
/// away before its keepalive saw it), is logged in again once; a no of the server (it can not reach the database)
/// is the answer as it is
async fn open_channel(
    live: &LiveSession,
    login: &Login,
    host: &str,
    port: u16,
    origin: &(String, u32),
) -> Option<Channel<Msg>> {
    let session = live.lock().await.clone();
    if !session.is_closed() {
        let opening = session.channel_open_direct_tcpip(host, u32::from(port), &origin.0, origin.1);
        match tokio::time::timeout(CONNECT_TIMEOUT, opening).await {
            Ok(Ok(channel)) => return Some(channel),
            Ok(Err(_)) if !session.is_closed() => return None,
            _ => {}
        }
    }
    let session = log_in_again(live, &session, login).await?;
    let opening = session.channel_open_direct_tcpip(host, u32::from(port), &origin.0, origin.1);
    tokio::time::timeout(CONNECT_TIMEOUT, opening)
        .await
        .ok()?
        .ok()
}

/// A new session in the place of the lost one; the one another connection made meanwhile, if there is one
async fn log_in_again(
    live: &LiveSession,
    lost: &Arc<Handle<KeyChecker>>,
    login: &Login,
) -> Option<Arc<Handle<KeyChecker>>> {
    let mut current = live.lock().await;
    if !Arc::ptr_eq(&current, lost) && !current.is_closed() {
        return Some(current.clone());
    }
    let session = Arc::new(login.session().await.ok()?);
    *current = session.clone();
    Some(session)
}

#[cfg(test)]
mod tests {
    use super::cable::Cable;
    use super::*;
    #[cfg(unix)]
    use crate::ssh_test_server::{new_key, TestSshAgent};
    use crate::ssh_test_server::{TestSshServer, PASSWORD, USER};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn settings(server: &TestSshServer, key_file: &str) -> SshSettings {
        SshSettings {
            host: "127.0.0.1".to_string(),
            port: server.port,
            user: USER.to_string(),
            key_file: key_file.to_string(),
            use_agent: false,
        }
    }

    fn trust_in(folder: &std::path::Path, accepted: Option<String>) -> SshTrust {
        SshTrust {
            known_hosts_file: Some(folder.join("known_hosts")),
            accepted,
        }
    }

    // A server of the test that writes back what it reads (the place of a database)
    async fn echo_server() -> u16 {
        let listener = TcpListener::bind((LOCAL_HOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let (mut reader, mut writer) = socket.split();
                    let _ = tokio::io::copy(&mut reader, &mut writer).await;
                });
            }
        });
        port
    }

    async fn says_back(tunnel: &Tunnel, text: &[u8]) -> Vec<u8> {
        let mut socket = tokio::net::TcpStream::connect((LOCAL_HOST, tunnel.local_port()))
            .await
            .unwrap();
        socket.write_all(text).await.unwrap();
        let mut answer = vec![0; text.len()];
        socket.read_exact(&mut answer).await.unwrap();
        answer
    }

    fn test_folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("ozden-db-tunnel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[tokio::test]
    async fn an_unknown_key_is_asked_then_kept_and_the_tunnel_carries_bytes() {
        let server = TestSshServer::start().await.unwrap();
        let target = echo_server().await;
        let folder = test_folder("unknown");
        let ssh = settings(&server, "");
        let password = Some(PASSWORD.to_string());

        let asked = Tunnel::open(
            &ssh,
            password.clone(),
            &trust_in(&folder, None),
            LOCAL_HOST,
            target,
        )
        .await;
        let error = asked.err().unwrap();
        let fingerprint = server.host_key.fingerprint(HashAlg::Sha256).to_string();
        assert_eq!(
            error,
            format!("{UNKNOWN_HOST_KEY} {fingerprint} ssh-ed25519")
        );

        let accepted = trust_in(&folder, Some(fingerprint));
        let tunnel = Tunnel::open(&ssh, password.clone(), &accepted, LOCAL_HOST, target)
            .await
            .unwrap();
        assert_eq!(says_back(&tunnel, b"SELECT 1").await, b"SELECT 1");
        assert_eq!(
            says_back(&tunnel, "İzmir".as_bytes()).await,
            "İzmir".as_bytes()
        );

        // the key is kept: the next time nothing is asked
        let again =
            Tunnel::open(&ssh, password, &trust_in(&folder, None), LOCAL_HOST, target).await;
        assert!(again.is_ok());
        let _ = std::fs::remove_dir_all(&folder);
    }

    // A network that went away and came back: the session of the tunnel is lost; the next connection logs it in
    // again, and the driver reaches its database (it stayed lost until the connection was opened again)
    #[tokio::test]
    async fn a_lost_session_is_logged_in_again() {
        let server = TestSshServer::start().await.unwrap();
        let target = echo_server().await;
        let folder = test_folder("lost");
        let cable = Cable::to(format!("{LOCAL_HOST}:{}", server.port)).await;
        let ssh = SshSettings {
            port: cable.port,
            ..settings(&server, "")
        };
        let fingerprint = server.host_key.fingerprint(HashAlg::Sha256).to_string();
        let trust = trust_in(&folder, Some(fingerprint));
        let tunnel = Tunnel::open(&ssh, Some(PASSWORD.into()), &trust, LOCAL_HOST, target)
            .await
            .unwrap();
        assert_eq!(says_back(&tunnel, b"before").await, b"before");
        cable.cut();
        cable.mend();
        assert_eq!(says_back(&tunnel, b"after").await, b"after");
        assert_eq!(says_back(&tunnel, b"again").await, b"again");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_changed_key_a_wrong_password_and_a_lost_target_are_refused() {
        let server = TestSshServer::start().await.unwrap();
        let target = echo_server().await;
        let folder = test_folder("refused");
        let ssh = settings(&server, "");
        let other_server = TestSshServer::start().await.unwrap();
        let other_key = other_server.host_key.clone();
        keys::known_hosts::learn_known_hosts_path(
            "127.0.0.1",
            server.port,
            &other_key,
            folder.join("known_hosts"),
        )
        .unwrap();
        let changed = Tunnel::open(
            &ssh,
            Some(PASSWORD.into()),
            &trust_in(&folder, None),
            LOCAL_HOST,
            target,
        )
        .await;
        assert!(changed
            .err()
            .unwrap()
            .contains("someone may stand between you and the server"));

        let _ = std::fs::remove_file(folder.join("known_hosts"));
        let fingerprint = server.host_key.fingerprint(HashAlg::Sha256).to_string();
        let trust = trust_in(&folder, Some(fingerprint));
        let wrong = Tunnel::open(&ssh, Some("wrong".into()), &trust, LOCAL_HOST, target).await;
        assert!(wrong
            .err()
            .unwrap()
            .contains("did not accept the user \"tester\" with the password"));

        // port 1: nothing listens there
        let lost = Tunnel::open(&ssh, Some(PASSWORD.into()), &trust, LOCAL_HOST, 1).await;
        assert!(lost
            .err()
            .unwrap()
            .contains("could not reach the database server 127.0.0.1:1"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_key_file_with_a_passphrase() {
        let server = TestSshServer::start().await.unwrap();
        let target = echo_server().await;
        let folder = test_folder("key");
        let key_file = folder.join("id_ed25519");
        server
            .write_client_key(&key_file, Some("a passphrase"))
            .unwrap();
        let ssh = settings(&server, key_file.to_str().unwrap());
        let fingerprint = server.host_key.fingerprint(HashAlg::Sha256).to_string();
        let trust = trust_in(&folder, Some(fingerprint));

        let without = Tunnel::open(&ssh, None, &trust, LOCAL_HOST, target).await;
        assert!(without.err().unwrap().contains("has a passphrase"));
        let tunnel = Tunnel::open(
            &ssh,
            Some("a passphrase".into()),
            &trust,
            LOCAL_HOST,
            target,
        )
        .await
        .unwrap();
        assert_eq!(says_back(&tunnel, b"over a key").await, b"over a key");
        let missing = settings(&server, "~/no-such-folder/id_ed25519");
        assert!(Tunnel::open(&missing, None, &trust, LOCAL_HOST, target)
            .await
            .err()
            .unwrap()
            .contains("could not be read"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    // The keys of an agent of the test (its own socket: SSH_AUTH_SOCK of the person is not read) offered to the server
    #[cfg(unix)]
    async fn log_in_with_test_agent(
        server: &TestSshServer,
        folder: &std::path::Path,
        name: &str,
        keys: &[PrivateKey],
    ) -> DbResult<()> {
        let socket = folder.join(format!("{name}.sock"));
        let _agent = TestSshAgent::start(&socket, keys).await.unwrap();
        let fingerprint = server.host_key.fingerprint(HashAlg::Sha256).to_string();
        let trust = trust_in(folder, Some(fingerprint));
        let mut session = connect_session(&settings(server, ""), &trust).await?;
        let agent = AgentClient::connect_uds(&socket).await.unwrap().dynamic();
        log_in_with_agent(&mut session, USER, agent).await
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_ssh_agent_offers_its_keys_until_the_server_accepts_one() {
        let server = TestSshServer::start().await.unwrap();
        let folder = test_folder("agent");
        let other_key = new_key().unwrap();

        let both = [other_key.clone(), server.client_key().clone()];
        assert!(log_in_with_test_agent(&server, &folder, "both", &both)
            .await
            .is_ok());
        let other = log_in_with_test_agent(&server, &folder, "other", &[other_key]).await;
        assert_eq!(
            other.err().unwrap(),
            "The SSH server did not accept the user \"tester\" with the keys of the SSH agent (1)."
        );
        let empty = log_in_with_test_agent(&server, &folder, "empty", &[]).await;
        assert!(empty
            .err()
            .unwrap()
            .starts_with("The SSH agent holds no key"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_agent_says_what_to_do() {
        assert!(
            agent_error(keys::Error::EnvVar("SSH_AUTH_SOCK")).contains("SSH_AUTH_SOCK is not set")
        );
        assert!(agent_error(keys::Error::BadAuthSock).contains("is not running"));
    }
}
