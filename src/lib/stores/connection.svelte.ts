import { invoke } from '@tauri-apps/api/core';
import { hasConnectionUrl, savedConnectionConfig } from '../connectionPolicy';

export interface ConnectionConfig {
  id?: string;
  name?: string;
  connection_type: string;
  host?: string;
  port?: number;
  database?: string;
  username?: string;
  password?: string;
  socket_path?: string;
  socket_path_enabled: boolean;
  read_only_mode: boolean;
  trust_server_certificate: boolean;
  ssh?: SshConfig;
  tls?: TlsConfig;
  connection_url?: string;
  redis_db_index?: number;
  /** Environment label for safety rail UI; stored in saved config JSON only. */
  environment?: 'production' | 'staging' | 'dev' | 'local' | null;
}

export interface SshConfig {
  host?: string;
  port?: number;
  username?: string;
  password?: string;
  private_key?: string;
  passphrase?: string;
  identity_files: string[];
  bastion_identity_files: string[];
  identities_only: boolean;
  use_agent: boolean;
  keepalive_interval?: number;
  use_bastion: boolean;
  bastion_host?: string;
  bastion_port?: number;
  bastion_user?: string;
  bastion_password?: string;
  bastion_passphrase?: string;
  bastion_private_key?: string;
}

export interface TlsConfig {
  enabled: boolean;
  ca_file?: string;
  cert_file?: string;
  key_file?: string;
  reject_unauthorized: boolean;
}

export interface ServerInfo {
  version_string: string;
  default_schema?: string;
  connection_type: string;
}

export interface SavedConnection {
  id: string;
  name: string;
  config_json: string;
  created_at: number;
  updated_at: number;
}

// ---------------------------------------------------------------------------
// Svelte 5 reactive state (runes)
// ---------------------------------------------------------------------------

export const connection = $state({
  sessionId: null as string | null,
  activeConfig: null as ConnectionConfig | null,
  savedConnectionId: null as string | null,
  serverInfo: null as ServerInfo | null,
  savedConnections: [] as SavedConnection[],
  isConnecting: false,
  isExecuting: false,
  isReconnecting: false,
  reconnectAttempt: 0,
  connectionError: null as string | null,
});

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

export async function connect(config: ConnectionConfig): Promise<string> {
  if (connection.isConnecting || connection.sessionId) throw new Error('A connection is already open or opening');
  connection.isConnecting = true;
  connection.connectionError = null;
  try {
    const sessionConfig = structuredClone($state.snapshot(config));
    // A URL overrides the saved endpoint and must never borrow its tab/history identity.
    if (hasConnectionUrl(sessionConfig)) delete sessionConfig.id;
    const id = await invoke<string>('connect', { config: sessionConfig });
    connection.activeConfig = sessionConfig;
    connection.savedConnectionId = sessionConfig.id ?? null;
    connection.sessionId = id;
    return id;
  } catch (e: any) {
    connection.connectionError = String(e);
    throw e;
  } finally {
    connection.isConnecting = false;
  }
}

export async function disconnect() {
  if (!connection.sessionId) return;
  await invoke('disconnect', { sessionId: connection.sessionId });
  connection.sessionId = null;
  connection.activeConfig = null;
  connection.savedConnectionId = null;
  connection.serverInfo = null;
  connection.isExecuting = false;
  connection.isReconnecting = false;
  connection.reconnectAttempt = 0;
}

export async function reconnect(): Promise<string> {
  if (!connection.activeConfig || connection.isConnecting || connection.isReconnecting) {
    throw new Error('No active connection configuration to reconnect.');
  }

  connection.isReconnecting = true;
  connection.connectionError = null;

  const maxAttempts = 3;
  let attempt = 0;

  try {
    // If a session exists, try graceful disconnect first
    if (connection.sessionId) {
      try {
        await invoke('disconnect', { sessionId: connection.sessionId });
      } catch {
        // Disconnect may fail if connection was lost
      }
      connection.sessionId = null;
    }

    const config = structuredClone($state.snapshot(connection.activeConfig));

    while (attempt < maxAttempts) {
      attempt++;
      connection.reconnectAttempt = attempt;
      try {
        const id = await invoke<string>('connect', { config });
        connection.sessionId = id;
        connection.reconnectAttempt = 0;
        connection.isReconnecting = false;
        return id;
      } catch (err) {
        if (attempt >= maxAttempts) throw err;
        // Exponential backoff: 1s, 2s, 4s...
        const backoffMs = Math.pow(2, attempt - 1) * 1000;
        await new Promise(r => setTimeout(r, backoffMs));
      }
    }
    throw new Error('Reconnection failed after maximum attempts.');
  } catch (e: any) {
    connection.connectionError = `Reconnection failed: ${String(e)}`;
    throw e;
  } finally {
    connection.isReconnecting = false;
    connection.reconnectAttempt = 0;
  }
}

export async function testConnection(config: ConnectionConfig): Promise<ServerInfo> {
  return invoke<ServerInfo>('test_connection', { config });
}

export async function testSshConnection(sshConfig: SshConfig): Promise<string> {
  return invoke<string>('test_ssh_connection', { sshConfig });
}

export async function loadSavedConnections() {
  connection.savedConnections = await invoke<SavedConnection[]>('list_connections');
}

export async function saveConnection(config: ConnectionConfig): Promise<string> {
  const savedConfig = savedConnectionConfig($state.snapshot(config));
  const id = await invoke<string>('save_connection', { config: savedConfig });
  config.id = id;
  await loadSavedConnections().catch(e => { connection.connectionError = `Saved, but could not refresh connections: ${String(e)}`; });
  return id;
}

export async function deleteSavedConnection(id: string) {
  await invoke('delete_connection', { id });
  await loadSavedConnections();
}
