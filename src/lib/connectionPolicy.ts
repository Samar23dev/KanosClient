import type { ConnectionConfig } from './stores/connection.svelte.ts';

export function hasConnectionUrl(config: ConnectionConfig): boolean {
  return !!config.connection_url?.trim();
}

export function savedConnectionConfig(config: ConnectionConfig): ConnectionConfig {
  if (hasConnectionUrl(config)) {
    throw new Error('Connection URLs cannot be saved. Connect without saving, or use host/port/database fields instead.');
  }
  const saved = structuredClone(config);
  delete saved.password;
  delete saved.connection_url;
  if (saved.ssh) {
    delete saved.ssh.password;
    delete saved.ssh.passphrase;
    delete saved.ssh.bastion_password;
    delete saved.ssh.bastion_passphrase;
  }
  return saved;
}

export function canExecuteQueries(connectionType: string, readOnly: boolean): boolean {
  return !readOnly || connectionType === 'sqlite';
}
