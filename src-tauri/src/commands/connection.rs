use std::sync::Arc;
use std::time::Duration;
use tauri::State;
use tokio::sync::Mutex;
use tokio::time::timeout;
use uuid::Uuid;

use crate::db::types::{
    ConnectionConfig, ConnectionType, ServerInfo, SshConfig, SupportedFeatures,
};
use crate::db::{create_driver, DatabaseDriver};
use crate::ssh::tunnel::{normalize_host, open_tunnel, validate_ssh_config, TunnelHandle};
use crate::state::{AppState, SessionState};

const DATABASE_TIMEOUT: Duration = Duration::from_secs(30);
const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(5);

fn default_port(kind: &ConnectionType) -> Result<u16, String> {
    match kind {
        ConnectionType::Postgres => Ok(5432),
        ConnectionType::Mysql | ConnectionType::Mariadb => Ok(3306),
        ConnectionType::SqlServer => Ok(1433),
        ConnectionType::Redis => Ok(6379),
        ConnectionType::Mongodb => Ok(27017),
        ConnectionType::Sqlite => Err("SSH cannot tunnel a local SQLite file".into()),
    }
}

/// Validate everything that could bypass the local forwarding endpoint before
/// opening an SSH connection. Both connect and test use this exact path.
fn tunnel_destination(config: &ConnectionConfig) -> Result<Option<(String, u16)>, String> {
    let Some(ssh) = &config.ssh else {
        return Ok(None);
    };
    validate_ssh_config(ssh).map_err(|e| e.to_string())?;
    let port = config
        .port
        .unwrap_or(default_port(&config.connection_type)?);
    if port == 0 {
        return Err("Database port must be between 1 and 65535".into());
    }
    if config.connection_url.is_some() {
        return Err("SSH with connection_url is unsupported: the URL can override the tunnel endpoint. Remove the URL and use separate host/port/credential fields".into());
    }
    if config.socket_path_enabled || config.socket_path.is_some() {
        return Err("SSH with a database socket path is unsupported; disable the socket and remove its path".into());
    }
    // MongoDB can discover and dial replica-set members outside the tunnel even
    // without a URL. Its driver must support directConnection before allowing it.
    if config.connection_type == ConnectionType::Mongodb {
        return Err("MongoDB over SSH is not supported yet: topology discovery can bypass a single-endpoint tunnel; the MongoDB driver needs directConnection support".into());
    }
    let fallback = if config.connection_type == ConnectionType::Redis {
        "127.0.0.1"
    } else {
        "localhost"
    };
    let host = normalize_host(config.host.as_deref().unwrap_or(fallback))
        .map_err(|e| format!("Invalid remote database host: {e}"))?;
    Ok(Some((host, port)))
}

async fn prepare_connection(
    mut config: ConnectionConfig,
) -> Result<(ConnectionConfig, Option<TunnelHandle>), String> {
    let tunnel = if let Some((host, port)) = tunnel_destination(&config)? {
        let ssh = config.ssh.as_ref().ok_or("Missing SSH configuration")?;
        let tunnel = open_tunnel(ssh, &host, port)
            .await
            .map_err(|e| e.to_string())?;
        config.host = Some(tunnel.local_host.clone());
        config.port = Some(tunnel.local_port);
        // SSH is owned here, not by the database driver.
        config.ssh = None;
        Some(tunnel)
    } else {
        None
    };
    Ok((config, tunnel))
}

async fn cleanup(
    driver: &mut (dyn DatabaseDriver + Send + Sync),
    tunnel: Option<TunnelHandle>,
) -> Result<(), String> {
    let result = match timeout(DISCONNECT_TIMEOUT, driver.disconnect()).await {
        Ok(result) => result.map_err(|e| format!("Database disconnect failed: {e}")),
        Err(_) => Err("Database disconnect timed out after 5 seconds".into()),
    };
    // Never let a database disconnect error skip SSH cleanup.
    if let Some(tunnel) = tunnel {
        tunnel.close().await;
    }
    result
}

fn with_cleanup_error(error: String, cleanup: Result<(), String>) -> String {
    match cleanup {
        Ok(()) => error,
        Err(cleanup) => format!("{error}; cleanup: {cleanup}"),
    }
}

#[tauri::command]
pub async fn connect(
    state: State<'_, AppState>,
    config: ConnectionConfig,
) -> Result<String, String> {
    let session_id = Uuid::new_v4().to_string();
    let original_config = config.clone();
    let (config, tunnel) = prepare_connection(config).await?;
    let mut driver = create_driver(config);
    let result = match timeout(DATABASE_TIMEOUT, driver.connect()).await {
        Ok(result) => result.map_err(|e| e.to_string()),
        Err(_) => Err("Database connection timed out after 30 seconds".into()),
    };
    if let Err(error) = result {
        return Err(with_cleanup_error(
            error,
            cleanup(driver.as_mut(), tunnel).await,
        ));
    }

    let mut pending = Some(SessionState {
        driver,
        tunnel,
        config: original_config,
    });
    // add_session consumes the driver even on lock failure. Keep ownership until
    // insertion succeeds so that failure still calls disconnect and closes SSH.
    let registered = match state.sessions.lock() {
        Ok(mut sessions) => {
            sessions.insert(
                session_id.clone(),
                Arc::new(Mutex::new(pending.take().unwrap())),
            );
            true
        }
        Err(_) => false,
    };
    if !registered {
        let mut session = pending.unwrap();
        return Err(with_cleanup_error(
            "Cannot register connection: session lock poisoned".into(),
            cleanup(session.driver.as_mut(), session.tunnel.take()).await,
        ));
    }
    Ok(session_id)
}

#[tauri::command]
pub async fn disconnect(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    // Lock before removal so a busy session remains reachable for a retry if
    // acquiring its lock times out (e.g. a long-running database query).
    let handle = {
        let sessions = state
            .sessions
            .lock()
            .map_err(|_| "Session lock poisoned".to_string())?;
        sessions.get(&session_id).cloned()
    };
    let Some(handle) = handle else {
        return Ok(());
    };
    let mut session = timeout(DISCONNECT_TIMEOUT, handle.lock()).await
        .map_err(|_| "Session is busy; could not acquire it within 5 seconds. Cancel the running operation and retry disconnect".to_string())?;
    state
        .remove_session(&session_id)
        .map_err(|e| e.to_string())?;
    let tunnel = session.tunnel.take();
    cleanup(session.driver.as_mut(), tunnel).await
}

#[tauri::command]
pub async fn test_connection(config: ConnectionConfig) -> Result<ServerInfo, String> {
    let (config, tunnel) = prepare_connection(config).await?;
    let mut driver = create_driver(config);
    let result = match timeout(DATABASE_TIMEOUT, driver.test_connection()).await {
        Ok(result) => result.map_err(|e| e.to_string()),
        Err(_) => Err("Database connection test timed out after 30 seconds".into()),
    };
    let cleanup = cleanup(driver.as_mut(), tunnel).await;
    match result {
        Ok(info) => {
            cleanup?;
            Ok(info)
        }
        Err(error) => Err(with_cleanup_error(error, cleanup)),
    }
}

#[tauri::command]
pub async fn test_ssh_connection(ssh_config: SshConfig) -> Result<String, String> {
    crate::ssh::tunnel::test_ssh(&ssh_config)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_supported_features(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<SupportedFeatures, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    Ok(session.driver.supported_features())
}

#[tauri::command]
pub async fn create_new_window(app_handle: tauri::AppHandle) -> Result<(), String> {
    let window_id = format!(
        "window-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis()
    );

    #[cfg(target_os = "macos")]
    let builder = tauri::WebviewWindowBuilder::new(
        &app_handle,
        &window_id,
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("KanosClient")
    .inner_size(1400.0, 900.0)
    .min_inner_size(1000.0, 600.0)
    .resizable(true)
    .decorations(true)
    .title_bar_style(tauri::TitleBarStyle::Overlay)
    .hidden_title(true);

    #[cfg(not(target_os = "macos"))]
    let builder = tauri::WebviewWindowBuilder::new(
        &app_handle,
        &window_id,
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("KanosClient")
    .inner_size(1400.0, 900.0)
    .min_inner_size(1000.0, 600.0)
    .resizable(true)
    .decorations(false);

    builder.build().map_err(|e| e.to_string())?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ssh_config(kind: ConnectionType) -> ConnectionConfig {
        ConnectionConfig {
            connection_type: kind,
            ssh: Some(SshConfig {
                host: Some("ssh.example.com".into()),
                username: Some("user".into()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn database_default_ports() {
        for (kind, port) in [
            (ConnectionType::Postgres, 5432),
            (ConnectionType::Mysql, 3306),
            (ConnectionType::Mariadb, 3306),
            (ConnectionType::SqlServer, 1433),
            (ConnectionType::Redis, 6379),
            (ConnectionType::Mongodb, 27017),
        ] {
            assert_eq!(default_port(&kind).unwrap(), port);
            if kind != ConnectionType::Mongodb {
                assert_eq!(
                    tunnel_destination(&ssh_config(kind)).unwrap().unwrap().1,
                    port
                );
            }
        }
        assert!(default_port(&ConnectionType::Sqlite).is_err());
    }

    #[test]
    fn destination_preserves_explicit_port_and_normalizes_ipv6() {
        let mut config = ssh_config(ConnectionType::Postgres);
        config.host = Some("[::1]".into());
        config.port = Some(15432);
        assert_eq!(
            tunnel_destination(&config).unwrap(),
            Some(("::1".into(), 15432))
        );
        config.port = Some(0);
        assert!(tunnel_destination(&config).is_err());
        config.port = None;
        config.host = Some("postgres://elsewhere/db".into());
        assert!(tunnel_destination(&config).is_err());
    }

    #[test]
    fn tunnel_bypasses_are_rejected_before_network_io() {
        let mut config = ssh_config(ConnectionType::Redis);
        config.connection_url = Some("redis://elsewhere:6379".into());
        assert!(tunnel_destination(&config)
            .unwrap_err()
            .contains("connection_url"));
        config.connection_url = Some(String::new());
        assert!(tunnel_destination(&config).is_err());
        config.connection_url = None;
        config.socket_path_enabled = true;
        assert!(tunnel_destination(&config).is_err());
        config.socket_path_enabled = false;
        config.socket_path = Some("/tmp/db.sock".into());
        assert!(tunnel_destination(&config).is_err());
        assert!(tunnel_destination(&ssh_config(ConnectionType::Sqlite)).is_err());
        assert!(tunnel_destination(&ssh_config(ConnectionType::Mongodb))
            .unwrap_err()
            .contains("directConnection"));
    }

    #[test]
    fn direct_url_connections_are_unchanged() {
        let config = ConnectionConfig {
            connection_url: Some("redis://localhost:6379".into()),
            ..Default::default()
        };
        assert_eq!(tunnel_destination(&config).unwrap(), None);
    }
}
