//! Fail-closed SSH forwarding using russh 0.48 and the user's known_hosts.
use crate::db::types::SshConfig;
use crate::error::{KanosError, KanosResult};
use async_trait::async_trait;
use russh::client::{self, Config as SshClientConfig, Handle, Handler};
use russh::Channel;
use russh_keys::{load_secret_key, PrivateKey};
use ssh_key::{HashAlg, PublicKey as SshPublicKey};
use std::net::Shutdown;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;

const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
const CHANNEL_TIMEOUT: Duration = Duration::from_secs(10);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);

pub struct TunnelHandle {
    pub local_port: u16,
    pub local_host: String,
    shutdown_tx: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl TunnelHandle {
    pub async fn close(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.task.as_mut() {
            // Keep ownership in self so cancellation of close also aborts it.
            if timeout(SHUTDOWN_TIMEOUT, &mut *task).await.is_err() {
                task.abort();
                let _ = task.await;
            }
        }
    }
}

impl Drop for TunnelHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Normalize a single hostname/IP, never a URL, socket path, or host:port pair.
/// Tuples passed to Tokio preserve IPv6 without ambiguous string formatting.
pub(crate) fn normalize_host(host: &str) -> Result<String, String> {
    let host = host.trim();
    let unbracketed = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
    if let Some(ip) = unbracketed {
        return ip
            .parse::<std::net::Ipv6Addr>()
            .map(|ip| ip.to_string())
            .map_err(|_| "Bracketed host must be an IPv6 address".to_string());
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Ok(ip.to_string());
    }
    if host.is_empty()
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    {
        return Err("Specify a single hostname or IP address (no URL, path, or port); set the port separately".to_string());
    }
    Ok(host.to_ascii_lowercase())
}

pub(crate) fn validate_ssh_config(ssh: &SshConfig) -> KanosResult<()> {
    if ssh.use_agent {
        return Err(KanosError::SshError("SSH agent authentication is not supported; disable use_agent and configure a key file or password".into()));
    }
    if ssh.use_bastion
        || ssh.bastion_host.is_some()
        || ssh.bastion_port.is_some()
        || ssh.bastion_user.is_some()
        || ssh.bastion_password.is_some()
        || ssh.bastion_private_key.is_some()
        || ssh.bastion_passphrase.is_some()
        || !ssh.bastion_identity_files.is_empty()
    {
        return Err(KanosError::SshError("SSH bastion/jump hosts are not supported; remove bastion options and connect directly to the SSH host".into()));
    }
    normalize_host(ssh.host.as_deref().unwrap_or(""))
        .map_err(|e| KanosError::SshError(format!("Invalid SSH host: {e}")))?;
    if ssh
        .username
        .as_deref()
        .map_or(true, |s| s.trim().is_empty())
    {
        return Err(KanosError::SshError("SSH username not specified".into()));
    }
    if ssh.port == Some(0) {
        return Err(KanosError::SshError(
            "SSH port must be between 1 and 65535".into(),
        ));
    }
    Ok(())
}

fn resolve_identity_files(ssh: &SshConfig) -> Vec<PathBuf> {
    if !ssh.identity_files.is_empty() {
        ssh.identity_files.iter().map(PathBuf::from).collect()
    } else if let Some(key) = &ssh.private_key {
        vec![PathBuf::from(key)]
    } else if !ssh.identities_only {
        home_dir()
            .map(|home| {
                ["id_ed25519", "id_ecdsa", "id_rsa"]
                    .iter()
                    .map(|name| home.join(".ssh").join(name))
                    .filter(|path| path.is_file())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

fn load_key(path: &Path, passphrase: Option<&str>) -> KanosResult<PrivateKey> {
    load_secret_key(path, passphrase)
        .map_err(|e| KanosError::SshError(format!("Cannot load key {}: {e}", path.display())))
}

#[derive(Debug, thiserror::Error)]
enum SshFailure {
    #[error("{0}")]
    Protocol(#[from] russh::Error),
    #[error("{0}")]
    HostKey(String),
}

struct TunnelHandler {
    host: String,
    port: u16,
}

fn verify_host_key(
    host: &str,
    port: u16,
    key: &SshPublicKey,
    known_hosts: &Path,
) -> Result<(), SshFailure> {
    // russh-keys 0.48 ignores marker lines. Conservatively reject a key revoked
    // anywhere in this file, even if an ordinary matching entry also exists.
    let marker_problem = match std::fs::read_to_string(known_hosts) {
        Ok(contents) => {
            ssh_key::known_hosts::KnownHosts::new(&contents).find_map(|entry| match entry {
                Ok(entry)
                    if entry.marker() == Some(&ssh_key::known_hosts::Marker::Revoked)
                        && entry.public_key().key_data() == key.key_data() =>
                {
                    Some("REVOKED SSH host key".to_string())
                }
                Err(e) => Some(format!("Cannot safely parse known_hosts: {e}")),
                _ => None,
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => Some(format!("Cannot read known_hosts: {e}")),
    };
    let problem = if let Some(problem) = marker_problem {
        problem
    } else {
        match russh_keys::check_known_hosts_path(host, port, key, known_hosts) {
            Ok(true) => return Ok(()),
            Ok(false) => "Unknown SSH host key".to_string(),
            Err(russh_keys::Error::KeyChanged { line }) => {
                format!("CHANGED SSH host key (known_hosts line {line}); possible impersonation")
            }
            Err(e) => format!("Cannot verify SSH host key: {e}"),
        }
    };
    Err(SshFailure::HostKey(format!(
        "{problem} for [{host}]:{port}. Presented {} fingerprint: {}. Verify this fingerprint with the server administrator through a trusted channel, then provision the verified key in {} using OpenSSH. Do not blindly trust ssh-keyscan output or remove an existing key. KanosClient has no host-key trust prompt and will not add keys automatically.",
        key.algorithm(), key.fingerprint(HashAlg::Sha256), known_hosts.display()
    )))
}

#[async_trait]
impl Handler for TunnelHandler {
    type Error = SshFailure;

    async fn check_server_key(&mut self, key: &SshPublicKey) -> Result<bool, Self::Error> {
        let path = home_dir().ok_or_else(|| SshFailure::HostKey(format!(
            "Cannot locate SSH known_hosts: HOME/USERPROFILE is unset. Presented fingerprint: {}. Configure a home directory and provision a verified ~/.ssh/known_hosts entry; no trust prompt is available.",
            key.fingerprint(HashAlg::Sha256)
        )))?.join(".ssh").join("known_hosts");
        verify_host_key(&self.host, self.port, key, &path)?;
        Ok(true)
    }
}

// russh's Handle::drop does not abort its detached session task. Shutting down
// a clone of its socket also interrupts handshake/auth on timeout/cancellation.
struct SocketGuard(std::net::TcpStream);
impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

struct SshSession {
    handle: Handle<TunnelHandler>,
    _socket: SocketGuard,
}

impl SshSession {
    async fn close(&mut self) {
        let _ = timeout(
            Duration::from_secs(1),
            self.handle.disconnect(
                russh::Disconnect::ByApplication,
                "KanosClient tunnel closed",
                "en",
            ),
        )
        .await;
        let _ = timeout(Duration::from_secs(1), &mut self.handle).await;
        let _ = self._socket.0.shutdown(Shutdown::Both);
    }
}

async fn authenticate(session: &mut Handle<TunnelHandler>, ssh: &SshConfig) -> KanosResult<()> {
    let user = ssh.username.as_deref().unwrap_or_default();
    let mut failures = Vec::new();
    for path in resolve_identity_files(ssh) {
        match load_key(&path, ssh.passphrase.as_deref()) {
            Ok(key) => match session.authenticate_publickey(user, Arc::new(key)).await {
                Ok(true) => return Ok(()),
                Ok(false) => failures.push(format!("key {} rejected", path.display())),
                Err(e) => {
                    return Err(KanosError::SshError(format!(
                        "Public-key authentication for {user} failed: {e}"
                    )))
                }
            },
            Err(e) => failures.push(e.to_string()),
        }
    }
    if let Some(password) = &ssh.password {
        match session.authenticate_password(user, password).await {
            Ok(true) => return Ok(()),
            Ok(false) => failures.push("password rejected".into()),
            Err(e) => {
                return Err(KanosError::SshError(format!(
                    "Password authentication for {user} failed: {e}"
                )))
            }
        }
    }
    if failures.is_empty() {
        failures.push("no usable identity files or password; configure an explicit key file/passphrase or password (SSH agent is unsupported)".into());
    }
    Err(KanosError::SshError(format!(
        "SSH authentication failed for {user}: {}",
        failures.join("; ")
    )))
}

async fn connect_session(ssh: &SshConfig) -> KanosResult<SshSession> {
    validate_ssh_config(ssh)?;
    let host =
        normalize_host(ssh.host.as_deref().unwrap_or_default()).map_err(KanosError::SshError)?;
    let port = ssh.port.unwrap_or(22);
    let tcp = TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|e| {
            KanosError::SshError(format!("Cannot reach SSH server [{host}]:{port}: {e}"))
        })?;
    let tcp = tcp
        .into_std()
        .map_err(|e| KanosError::SshError(format!("SSH socket: {e}")))?;
    let socket = SocketGuard(
        tcp.try_clone()
            .map_err(|e| KanosError::SshError(format!("SSH socket clone: {e}")))?,
    );
    let tcp =
        TcpStream::from_std(tcp).map_err(|e| KanosError::SshError(format!("SSH socket: {e}")))?;
    let keepalive = ssh.keepalive_interval.unwrap_or(30);
    let cfg = Arc::new(SshClientConfig {
        keepalive_interval: (keepalive > 0).then(|| Duration::from_secs(keepalive)),
        keepalive_max: 3,
        ..SshClientConfig::default()
    });
    let handle = client::connect_stream(
        cfg,
        tcp,
        TunnelHandler {
            host: host.clone(),
            port,
        },
    )
    .await
    .map_err(|e| KanosError::SshError(format!("SSH handshake with [{host}]:{port} failed: {e}")))?;
    let mut session = SshSession {
        handle,
        _socket: socket,
    };
    if let Err(e) = authenticate(&mut session.handle, ssh).await {
        session.close().await;
        return Err(e);
    }
    Ok(session)
}

async fn open_channel(
    session: &SshSession,
    host: &str,
    port: u16,
    origin_port: u16,
) -> KanosResult<Channel<client::Msg>> {
    timeout(CHANNEL_TIMEOUT, session.handle.channel_open_direct_tcpip(
        host, u32::from(port), "127.0.0.1", u32::from(origin_port),
    )).await
        .map_err(|_| KanosError::SshError(format!("SSH forwarding to [{host}]:{port} timed out; check destination reachability and AllowTcpForwarding")))?
        .map_err(|e| KanosError::SshError(format!("SSH forwarding to [{host}]:{port} failed: {e}; check destination and SSH server forwarding permissions")))
}

pub async fn open_tunnel(
    ssh: &SshConfig,
    remote_host: &str,
    remote_port: u16,
) -> KanosResult<TunnelHandle> {
    validate_ssh_config(ssh)?;
    let remote_host = normalize_host(remote_host).map_err(KanosError::SshError)?;
    if remote_port == 0 {
        return Err(KanosError::SshError(
            "Remote database port must not be zero".into(),
        ));
    }
    // Retain this listener for the entire tunnel lifetime: no reserve/rebind race.
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| KanosError::SshError(format!("Cannot bind local SSH listener: {e}")))?;
    let local_port = listener
        .local_addr()
        .map_err(|e| KanosError::SshError(format!("Cannot inspect SSH listener: {e}")))?
        .port();
    let mut session = timeout(STARTUP_TIMEOUT, connect_session(ssh)).await
        .map_err(|_| KanosError::SshError("SSH connection/authentication timed out after 30 seconds; check SSH host, port, and credentials".into()))??;
    // Probe forwarding before reporting readiness; reuse this channel for the
    // first database connection, rather than opening a throwaway DB connection.
    let channel = match open_channel(&session, &remote_host, remote_port, local_port).await {
        Ok(channel) => channel,
        Err(e) => {
            session.close().await;
            return Err(e);
        }
    };
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
    let task = tokio::spawn(async move {
        let mut first_channel = Some(channel);
        let mut proxies = JoinSet::new();
        loop {
            tokio::select! {
                biased;
                _ = &mut shutdown_rx => break,
                result = &mut session.handle => {
                    if let Err(e) = result { log::warn!("SSH session ended: {e}"); }
                    // The handle future has completed; do not poll it again.
                    return;
                }
                _ = proxies.join_next(), if !proxies.is_empty() => {},
                result = listener.accept() => {
                    let (tcp, peer) = match result {
                        Ok(pair) => pair,
                        Err(e) => { log::error!("SSH listener accept failed: {e}"); break; }
                    };
                    let channel = if let Some(channel) = first_channel.take() {
                        Ok(channel)
                    } else {
                        tokio::select! {
                            biased;
                            _ = &mut shutdown_rx => break,
                            result = open_channel(&session, &remote_host, remote_port, peer.port()) => result,
                        }
                    };
                    match channel {
                        Ok(channel) => { proxies.spawn(proxy(tcp, channel)); }
                        Err(e) => log::error!("{e}"),
                    }
                }
            }
        }
        // JoinSet also aborts all proxies on cancellation/drop.
        proxies.abort_all();
        drop(first_channel);
        drop(listener);
        session.close().await;
    });
    Ok(TunnelHandle {
        local_port,
        local_host: "127.0.0.1".into(),
        shutdown_tx: Some(shutdown_tx),
        task: Some(task),
    })
}

async fn proxy(mut tcp: TcpStream, channel: Channel<client::Msg>) {
    let mut stream = channel.into_stream();
    if let Err(e) = tokio::io::copy_bidirectional(&mut tcp, &mut stream).await {
        log::debug!("SSH forwarding stream ended: {e}");
    }
}

pub async fn test_ssh(ssh: &SshConfig) -> KanosResult<String> {
    let mut session = timeout(STARTUP_TIMEOUT, connect_session(ssh))
        .await
        .map_err(|_| {
            KanosError::SshError("SSH connection/authentication timed out after 30 seconds".into())
        })??;
    session.close().await;
    Ok(format!(
        "SSH connection to {}@{} successful (host key verified)",
        ssh.username.as_deref().unwrap_or_default(),
        ssh.host.as_deref().unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostnames_and_ipv6_are_unambiguous() {
        for (input, expected) in [
            (" EXAMPLE.com ", "example.com"),
            ("127.0.0.1", "127.0.0.1"),
            ("[::1]", "::1"),
            ("::1", "::1"),
        ] {
            assert_eq!(normalize_host(input).unwrap(), expected);
        }
        for host in [
            "",
            "ssh://host",
            "host:22",
            "/tmp/db.sock",
            "user@host",
            "host name",
            "[host]",
            "host,other",
        ] {
            assert!(normalize_host(host).is_err(), "{host}");
        }
    }

    #[test]
    fn unsupported_options_are_rejected() {
        let mut ssh = SshConfig {
            host: Some("localhost".into()),
            username: Some("user".into()),
            ..Default::default()
        };
        assert!(validate_ssh_config(&ssh).is_ok());
        ssh.use_agent = true;
        assert!(validate_ssh_config(&ssh).is_err());
        ssh.use_agent = false;
        ssh.bastion_port = Some(22);
        assert!(validate_ssh_config(&ssh).is_err());
        ssh.bastion_port = None;
        ssh.port = Some(0);
        assert!(validate_ssh_config(&ssh).is_err());
    }

    #[test]
    fn identities_only_does_not_fall_back_to_home_keys() {
        let ssh = SshConfig {
            identities_only: true,
            ..Default::default()
        };
        assert!(resolve_identity_files(&ssh).is_empty());
        let ssh = SshConfig {
            private_key: Some("/missing/explicit_key".into()),
            ..ssh
        };
        assert_eq!(
            resolve_identity_files(&ssh),
            vec![PathBuf::from("/missing/explicit_key")]
        );
    }

    #[test]
    fn known_hosts_rejects_unknown_changed_and_wrong_port_with_fingerprint() {
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let fixture = Fixture(
            std::env::temp_dir().join(format!("kanoclient-known-hosts-{}", uuid::Uuid::new_v4())),
        );
        let key = SshPublicKey::from_openssh(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ",
        )
        .unwrap();
        let changed = SshPublicKey::from_openssh(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAILIG2T/B0l0gaqj3puu510tu9N1OkQ4znY3LYuEm5zCF",
        )
        .unwrap();
        let missing = verify_host_key("localhost", 2222, &key, &fixture.0)
            .unwrap_err()
            .to_string();
        assert!(missing.contains("Unknown SSH host key"));
        assert!(missing.contains(&key.fingerprint(HashAlg::Sha256).to_string()));
        assert!(missing.contains("no host-key trust prompt"));
        std::fs::write(
            &fixture.0,
            format!("[localhost]:2222 {}\n", key.to_openssh().unwrap()),
        )
        .unwrap();
        assert!(verify_host_key("localhost", 2222, &key, &fixture.0).is_ok());
        assert!(verify_host_key("localhost", 22, &key, &fixture.0).is_err());
        assert!(verify_host_key("otherhost", 2222, &key, &fixture.0).is_err());
        let error = verify_host_key("localhost", 2222, &changed, &fixture.0)
            .unwrap_err()
            .to_string();
        assert!(error.contains("CHANGED SSH host key"));
        assert!(error.contains(&changed.fingerprint(HashAlg::Sha256).to_string()));
        std::fs::write(
            &fixture.0,
            format!("localhost {}\n", key.to_openssh().unwrap()),
        )
        .unwrap();
        assert!(verify_host_key("localhost", 22, &key, &fixture.0).is_ok());
        // Hashed entries use the same verification API as literal hostnames.
        std::fs::write(
            &fixture.0,
            format!(
                "|1|O33ESRMWPVkMYIwJ1Uw+n877jTo=|nuuC5vEqXlEZ/8BXQR7m619W6Ak= {}\n",
                changed.to_openssh().unwrap()
            ),
        )
        .unwrap();
        assert!(verify_host_key("example.com", 22, &changed, &fixture.0).is_ok());
        std::fs::write(
            &fixture.0,
            format!(
                "localhost {}\n@revoked * {}\n",
                key.to_openssh().unwrap(),
                key.to_openssh().unwrap()
            ),
        )
        .unwrap();
        assert!(verify_host_key("localhost", 22, &key, &fixture.0)
            .unwrap_err()
            .to_string()
            .contains("REVOKED"));
        std::fs::write(&fixture.0, "localhost malformed-key\n").unwrap();
        assert!(verify_host_key("localhost", 22, &key, &fixture.0).is_err());
    }

    #[tokio::test]
    async fn close_drop_and_cancelled_close_terminate_owned_tasks() {
        for mode in 0..3 {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let addr = listener.local_addr().unwrap();
            let (tx, _rx) = oneshot::channel();
            let task = tokio::spawn(async move {
                let _listener = listener;
                std::future::pending::<()>().await;
            });
            let abort = task.abort_handle();
            let tunnel = TunnelHandle {
                local_port: addr.port(),
                local_host: addr.ip().to_string(),
                shutdown_tx: Some(tx),
                task: Some(task),
            };
            assert!(
                TcpListener::bind(addr).await.is_err(),
                "listener must stay reserved"
            );
            match mode {
                0 => tunnel.close().await,
                1 => drop(tunnel),
                _ => {
                    assert!(timeout(Duration::from_millis(1), tunnel.close())
                        .await
                        .is_err());
                }
            }
            timeout(Duration::from_secs(1), async {
                while !abort.is_finished() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            assert!(TcpListener::bind(addr).await.is_ok());
        }
    }
}
