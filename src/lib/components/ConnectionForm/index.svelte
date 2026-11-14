<script lang="ts">
  import {
    connect,
    connection,
    testConnection,
    saveConnection,
    deleteSavedConnection,
    loadSavedConnections,
    type ConnectionConfig,
    type SavedConnection,
  } from '$lib/stores/connection.svelte.ts';
  import { onMount } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { hasConnectionUrl } from '$lib/connectionPolicy';
  import { open, confirm } from '@tauri-apps/plugin-dialog';
  import ContextMenu, { type ContextMenuItem } from '../ContextMenu/index.svelte';

  interface Props {
    onConnected: (sessionId: string) => void | Promise<void>;
    toast?: { show: (type: 'success' | 'error' | 'warning' | 'info', msg: string) => void };
  }

  let { onConnected, toast }: Props = $props();
  const nativeRuntime = isTauri();
  const dbTypes = [
    { id: 'postgres', label: 'PostgreSQL', icon: 'PG', defaultPort: 5432 },
    { id: 'mysql', label: 'MySQL', icon: 'MY', defaultPort: 3306 },
    { id: 'mariadb', label: 'MariaDB', icon: 'MA', defaultPort: 3306 },
    { id: 'sqlite', label: 'SQLite', icon: 'SL', defaultPort: null },
    { id: 'sql_server', label: 'SQL Server', icon: 'MS', defaultPort: 1433 },
    { id: 'redis', label: 'Redis', icon: 'RE', defaultPort: 6379 },
    { id: 'mongodb', label: 'MongoDB', icon: 'MO', defaultPort: 27017 },
  ];

  let selectedType = $state('postgres');
  let isTesting = $state(false);
  let testResult = $state<string | null>(null);
  let showSsh = $state(false);
  let isSaving = $state(false);
  let isOpening = $state(false);
  let isBrowsing = $state(false);
  let formError = $state<string | null>(null);
  let search = $state('');
  let busy = $derived(isTesting || isSaving || isOpening || isBrowsing || connection.isConnecting);
  let selectedDb = $derived(dbTypes.find(db => db.id === selectedType));
  let savedConnections = $derived(connection.savedConnections.map(saved => ({ saved, ...savedInfo(saved) })));
  let filteredConnections = $derived(savedConnections.filter(item =>
    `${item.saved.name} ${item.label} ${item.endpoint}`.toLowerCase().includes(search.trim().toLowerCase())
  ));

  function freshConfig(typeId: string): ConnectionConfig {
    return {
      connection_type: typeId,
      host: typeId === 'sqlite' ? '' : 'localhost',
      port: dbTypes.find(db => db.id === typeId)?.defaultPort ?? undefined,
      database: '', username: '', password: '', name: '',
      socket_path_enabled: false, read_only_mode: false, trust_server_certificate: false,
      environment: null,
    };
  }

  let form = $state<ConnectionConfig>(freshConfig('postgres'));

  function newConnection() {
    if (busy) return;
    form = freshConfig(selectedType);
    showSsh = false;
    testResult = null;
    formError = null;
  }

  function selectDbType(typeId: string) {
    if (busy || typeId === selectedType) return;
    selectedType = typeId;
    const dbInfo = dbTypes.find(d => d.id === typeId)!;
    form = {
      ...form,
      id: undefined,
      connection_type: typeId,
      host: typeId === 'sqlite' ? '' : 'localhost',
      database: '',
      connection_url: undefined,
      ssh: undefined,
      tls: undefined,
      port: dbInfo.defaultPort ?? undefined,
    };
    testResult = null;
    formError = null;
    showSsh = false;
  }

  function validatedConfig(): ConnectionConfig {
    if (selectedType === 'sqlite' && !form.host?.trim()) throw new Error('Choose a database file or enter :memory:');
    const config = structuredClone($state.snapshot(form));
    config.name = config.name?.trim() || undefined;
    if (selectedType === 'sqlite') {
      config.host = config.host!.trim();
      config.ssh = undefined;
      config.tls = undefined;
    }
    return config;
  }

  async function browseSqlite() {
    if (busy || !nativeRuntime) return;
    isBrowsing = true;
    try {
      const path = await open({ multiple: false, directory: false, filters: [{ name: 'SQLite', extensions: ['db', 'sqlite', 'sqlite3'] }, { name: 'All files', extensions: ['*'] }] });
      if (typeof path === 'string') form.host = path;
    } catch (e) { formError = String(e); }
    finally { isBrowsing = false; }
  }

  function toggleSsh() {
    if (busy) return;
    showSsh = !showSsh;
    form.ssh = showSsh ? form.ssh ?? {
      identity_files: [], bastion_identity_files: [], identities_only: false,
      use_agent: false, use_bastion: false, port: 22,
    } : undefined;
  }

  async function handleTest() {
    if (busy || !nativeRuntime) return;
    isTesting = true;
    testResult = null;
    formError = null;
    try {
      const info = await testConnection(validatedConfig());
      testResult = `✓ Connected: ${info.version_string}`;
    } catch (e) {
      testResult = `✕ ${String(e)}`;
    } finally { isTesting = false; }
  }

  async function handleConnect() {
    if (busy || !nativeRuntime) return;
    isOpening = true;
    formError = null;
    try {
      const config = validatedConfig();
      // URL endpoints are session-only, even when a name or previous saved ID is present.
      if (hasConnectionUrl(config)) delete config.id;
      else if (config.name?.trim() || config.id) {
        await saveConnection(config);
        form.id = config.id;
      }
      const sid = await connect(config);
      await onConnected(sid);
    } catch (e) {
      formError = String(e);
      toast?.show('error', formError);
    } finally { isOpening = false; }
  }

  async function handleSave() {
    if (busy || !nativeRuntime || hasConnectionUrl(form)) return;
    isSaving = true;
    formError = null;
    try {
      const config = validatedConfig();
      await saveConnection(config);
      form.id = config.id;
      toast?.show('success', 'Connection saved without passwords or passphrases');
    } catch (e) { formError = String(e); }
    finally { isSaving = false; }
  }

  function handleLoadConnection(saved: SavedConnection) {
    if (busy) return;
    try {
      const config = JSON.parse(saved.config_json) as ConnectionConfig;
      form = { ...config, id: saved.id };
      selectedType = config.connection_type;
      showSsh = !!config.ssh;
      testResult = null;
      formError = null;
    } catch (e) { formError = `Invalid saved connection: ${String(e)}`; }
  }

  function savedInfo(saved: SavedConnection) {
    try {
      const config = JSON.parse(saved.config_json) as ConnectionConfig;
      const db = dbTypes.find(db => db.id === config.connection_type);
      // Never expose a legacy connection URL: it may contain credentials.
      const endpoint = hasConnectionUrl(config) ? 'Session-only URL' : config.connection_type === 'sqlite'
        ? config.host || 'Database file'
        : `${config.host || 'localhost'}${config.port ? `:${config.port}` : ''}${config.database ? ` / ${config.database}` : ''}`;
      return { icon: db?.icon ?? 'DB', label: db?.label ?? config.connection_type, endpoint };
    } catch { return { icon: 'DB', label: 'Unavailable', endpoint: 'Invalid saved configuration' }; }
  }

  let contextMenu = $state<{ x: number; y: number; item: SavedConnection } | null>(null);

  async function handleDelete(saved: SavedConnection) {
    if (busy) return;
    const name = saved.name || 'Untitled connection';
    let confirmed = false;
    try {
      if (nativeRuntime) {
        confirmed = await confirm(
          `Are you sure you want to delete connection "${name}"?\nAll associated tabs and history will also be removed.`,
          { title: 'Delete Connection', kind: 'warning' }
        );
      } else {
        confirmed = typeof window !== 'undefined' ? window.confirm(`Delete connection "${name}"?`) : false;
      }
    } catch {
      confirmed = typeof window !== 'undefined' ? window.confirm(`Delete connection "${name}"?`) : false;
    }

    if (!confirmed) return;

    try {
      await deleteSavedConnection(saved.id);
      toast?.show('success', `Deleted connection "${name}"`);
      if (form.id === saved.id) {
        newConnection();
      }
    } catch (e) {
      formError = `Failed to delete connection: ${String(e)}`;
      toast?.show('error', `Failed to delete connection: ${String(e)}`);
    }
  }

  function handleDuplicate(saved: SavedConnection) {
    handleLoadConnection(saved);
    form.id = undefined;
    form.name = `${saved.name || 'Untitled'} (copy)`;
    toast?.show('info', `Duplicated "${saved.name || 'connection'}" as draft`);
  }

  function handleItemContextMenu(e: MouseEvent, saved: SavedConnection) {
    e.preventDefault();
    e.stopPropagation();
    contextMenu = { x: e.clientX, y: e.clientY, item: saved };
  }

  function getConnectionContextMenuItems(saved: SavedConnection): ContextMenuItem[] {
    return [
      {
        label: 'Connect',
        icon: '⚡',
        action: () => {
          handleLoadConnection(saved);
          void handleConnect();
        },
      },
      {
        label: 'Edit Connection',
        icon: '✎',
        action: () => {
          handleLoadConnection(saved);
        },
      },
      {
        label: 'Duplicate',
        icon: '⇄',
        action: () => {
          handleDuplicate(saved);
        },
      },
      { separator: true },
      {
        label: 'Delete Connection',
        icon: '🗑',
        danger: true,
        action: () => {
          void handleDelete(saved);
        },
      },
    ];
  }

  onMount(() => {
    if (nativeRuntime) loadSavedConnections().catch(e => { formError = String(e); });
  });
</script>

<div class="connection-page">
  <aside class="conn-sidebar" aria-label="Saved connections">
    <div class="conn-sidebar__header">
      <h2>Connections <span class="count">{connection.savedConnections.length}</span></h2>
      <button type="button" class="btn btn--secondary conn-sidebar__new" onclick={newConnection} disabled={busy}>+ New connection</button>
      <label class="sr-only" for="connection-search">Search saved connections</label>
      <input id="connection-search" type="search" bind:value={search} placeholder="Search connections…" disabled={busy} />
    </div>
    <div class="conn-sidebar__list">
      {#each filteredConnections as item (item.saved.id)}
        <div
          class="conn-sidebar__item"
          class:conn-sidebar__item--active={form.id === item.saved.id}
          aria-current={form.id === item.saved.id ? 'true' : undefined}
          onclick={() => handleLoadConnection(item.saved)}
          oncontextmenu={(e) => handleItemContextMenu(e, item.saved)}
          role="button"
          tabindex="0"
          onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); handleLoadConnection(item.saved); } }}
        >
          <span class="db-monogram" aria-hidden="true">{item.icon}</span>
          <span class="conn-sidebar__item-copy">
            <span class="conn-sidebar__item-name">{item.saved.name || 'Untitled connection'}</span>
            <span class="conn-sidebar__item-detail">{item.label} · {item.endpoint}</span>
          </span>
          <button
            type="button"
            class="conn-sidebar__item-delete"
            title="Delete connection"
            aria-label="Delete {item.saved.name || 'connection'}"
            onclick={(e) => {
              e.stopPropagation();
              void handleDelete(item.saved);
            }}
            disabled={busy}
          >
            ✕
          </button>
        </div>
      {:else}
        <div class="sidebar-empty">
          <p>{search.trim() ? 'No matching connections' : 'No saved connections yet'}</p>
          <span>{search.trim() ? 'Try a name, database type, or host.' : 'Name and save a connection to find it here next time.'}</span>
        </div>
      {/each}
    </div>
    <p class="sidebar-footnote">Saved locally. Secrets stay in memory.</p>
  </aside>

  <form class="conn-main" onsubmit={(event) => { event.preventDefault(); void handleConnect(); }} aria-busy={busy}>
    <div class="conn-scroll">
      <div class="conn-content">
        <header class="page-heading">
          <p class="eyebrow">Database workspace</p>
          <h1>{form.id ? 'Edit connection' : 'New connection'}</h1>
          <p>Choose your database and configure a connection to get started.</p>
        </header>

        <fieldset class="connection-editor" disabled={busy}>
          <legend class="sr-only">Connection configuration</legend>
          <div class="database-picker">
            <h2>Database type</h2>
            <div class="db-type-grid" role="group" aria-label="Database type">
              {#each dbTypes as db}
                <button type="button" class="db-type-btn" class:db-type-btn--active={selectedType === db.id}
                  aria-pressed={selectedType === db.id} onclick={() => selectDbType(db.id)}>
                  <span class="db-monogram" aria-hidden="true">{db.icon}</span>
                  <span>{db.label}</span>
                </button>
              {/each}
            </div>
          </div>

          <div class="configuration-layout">
            <section class="config-card" aria-labelledby="config-heading">
              <header class="config-card__header">
                <div><h2 id="config-heading">{selectedDb?.label ?? selectedType} connection</h2><p>Connection details</p></div>
                <span class="status-badge" class:status-badge--experimental={selectedType !== 'sqlite'}>{selectedType === 'sqlite' ? 'Available' : 'Experimental'}</span>
              </header>
              <div class="config-card__body">

                <div class="form-group">
                  <label for="conn-name">Connection name <span class="optional">(optional)</span></label>
                  <input id="conn-name" type="text" bind:value={form.name} placeholder="e.g. Local development" />
                </div>

                {#if selectedType === 'sqlite'}
                  <div class="form-group">
                    <label for="sqlite-path">Database file path</label>
                    <div class="path-input">
                      <input id="sqlite-path" type="text" bind:value={form.host} placeholder="/path/to/database.db or :memory:" aria-describedby="sqlite-path-help" />
                      <button type="button" class="btn btn--secondary" onclick={browseSqlite} disabled={!nativeRuntime || busy}>Browse…</button>
                    </div>
                    <p class="field-help" id="sqlite-path-help">Choose a SQLite file, or enter <code>:memory:</code> for a temporary database.</p>
                  </div>
                {:else}
                  {#if selectedType === 'mongodb'}
                    <div class="form-group">
                      <label for="conn-url">Connection URL <span class="optional">(optional, never saved)</span></label>
                      <input id="conn-url" type="password" autocomplete="off" bind:value={form.connection_url} placeholder="mongodb://…" aria-describedby="url-help" />
                      <p class="field-help" id="url-help">Overrides endpoint fields. Connect without saving; reenter next time. Session tabs will not be restored from a saved endpoint.</p>
                    </div>
                  {/if}
                  <div class="form-row form-row--endpoint">
                    <div class="form-group">
                      <label for="conn-host">Host</label>
                      <input id="conn-host" type="text" bind:value={form.host} placeholder="localhost" />
                    </div>
                    <div class="form-group">
                      <label for="conn-port">Port</label>
                      <input id="conn-port" type="number" bind:value={form.port} />
                    </div>
                  </div>
                  <div class="form-group">
                    <label for="conn-db">Database</label>
                    <input id="conn-db" type="text" bind:value={form.database} placeholder="mydb" />
                  </div>
                  <div class="form-row">
                    <div class="form-group">
                      <label for="conn-user">Username</label>
                      <input id="conn-user" type="text" bind:value={form.username} autocomplete="username" />
                    </div>
                    <div class="form-group">
                      <label for="conn-pass">Password</label>
                      <input id="conn-pass" type="password" bind:value={form.password} autocomplete="current-password" />
                    </div>
                  </div>

                  {#if selectedType === 'sql_server'}
                    <div class="option-row">
                      <input id="trust-certificate" type="checkbox" bind:checked={form.trust_server_certificate} aria-describedby="trust-help" />
                      <div><label for="trust-certificate">Trust server certificate</label><p id="trust-help">Skip certificate verification. Enable only for servers you trust.</p></div>
                    </div>
                  {/if}

                  <div class="ssh-section">
                    <button type="button" class="toggle-section" onclick={toggleSsh} aria-expanded={showSsh} aria-controls="ssh-settings">
                      <span aria-hidden="true">{showSsh ? '−' : '+'}</span> SSH tunnel <span class="toggle-section__state">{showSsh ? 'Enabled' : 'Optional'}</span>
                    </button>
                    <div id="ssh-settings" hidden={!showSsh}>
                      {#if showSsh}
                        <div class="subsection">
                          <div class="form-row form-row--endpoint">
                            <div class="form-group">
                              <label for="ssh-host">SSH host</label>
                              <input id="ssh-host" type="text" bind:value={form.ssh!.host} placeholder="ssh.example.com" />
                            </div>
                            <div class="form-group">
                              <label for="ssh-port">SSH port</label>
                              <input id="ssh-port" type="number" bind:value={form.ssh!.port} placeholder="22" />
                            </div>
                          </div>
                          <div class="form-row">
                            <div class="form-group">
                              <label for="ssh-username">SSH username</label>
                              <input id="ssh-username" type="text" bind:value={form.ssh!.username} />
                            </div>
                            <div class="form-group">
                              <label for="ssh-password">SSH password</label>
                              <input id="ssh-password" type="password" bind:value={form.ssh!.password} autocomplete="off" />
                            </div>
                          </div>
                          <div class="form-group">
                            <label for="ssh-private_key">Private key file</label>
                            <input id="ssh-private_key" type="text" bind:value={form.ssh!.private_key} placeholder="~/.ssh/id_rsa" />
                          </div>
                          <div class="form-group">
                            <label for="ssh-passphrase">Private key passphrase <span class="optional">(not saved)</span></label>
                            <input id="ssh-passphrase" type="password" bind:value={form.ssh!.passphrase} autocomplete="off" />
                          </div>
                          {#if form.ssh?.use_bastion}
                            <div class="form-group">
                              <label for="bastion-password">Bastion password <span class="optional">(not saved)</span></label>
                              <input id="bastion-password" type="password" bind:value={form.ssh!.bastion_password} autocomplete="off" />
                            </div>
                            <div class="form-group">
                              <label for="bastion-passphrase">Bastion key passphrase <span class="optional">(not saved)</span></label>
                              <input id="bastion-passphrase" type="password" bind:value={form.ssh!.bastion_passphrase} autocomplete="off" />
                            </div>
                          {/if}
                        </div>
                      {/if}
                    </div>
                  </div>
                {/if}

                <div class="option-row">
                  <input id="read-only" type="checkbox" bind:checked={form.read_only_mode} aria-describedby="read-only-help" />
                  <div>
                    <label for="read-only">Read-only workspace</label>
                    <p id="read-only-help">{selectedType === 'sqlite' ? 'SQLite queries allowed; writes rejected natively.' : 'Query execution disabled for remote drivers.'} Table edits disabled.</p>
                  </div>
                </div>

                <div class="form-group">
                  <label for="environment-label">Environment label</label>
                  <select id="environment-label" bind:value={form.environment}>
                    <option value={null}>None (default)</option>
                    <option value="local">Local / Development</option>
                    <option value="dev">Dev</option>
                    <option value="staging">Staging</option>
                    <option value="production">⚠ Production</option>
                  </select>
                  <p class="field-hint">Colour-codes the title bar and enables destructive-query guards on Production connections.</p>
                </div>
              </div>
            </section>

            <aside class="context-panel" aria-label="Connection help">
              <h2>{selectedType === 'sqlite' ? 'A local starting point' : 'Before you connect'}</h2>
              <p>{selectedType === 'sqlite' ? 'SQLite opens a database file directly. No server or credentials needed.' : 'Enter your server endpoint and credentials. Test the connection before opening your workspace.'}</p>
              {#if selectedType !== 'sqlite'}
                <p class="experimental-notice">Remote drivers are experimental, not production-ready. Use disposable data to verify behavior.</p>
              {/if}
              {#if !nativeRuntime}
                <div class="preview-notice" role="status"><h3>Browser preview</h3><p>Database connections and native file dialogs require the Tauri desktop app.</p></div>
              {/if}
              <details>
                <summary>Credentials &amp; privacy</summary>
                <p>Saved connections never store database, SSH, or bastion passwords or key passphrases. Credentials remain only in memory for the active connection; reenter them when reconnecting.</p>
                <p>Connection URLs are session-only and never saved.</p>
              </details>
              <details>
                <summary>Local storage &amp; migration</summary>
                <p>Connections, tabs, and history use Tauri’s application-data directory. Legacy application data is not imported yet.</p>
              </details>
            </aside>
          </div>
        </fieldset>
      </div>
    </div>

    <footer class="action-footer">
      <div class="action-footer__inner">
        <div class="action-feedback" aria-live="polite">
          {#if formError}<div class="test-result test-result--err" role="alert">{formError}</div>{/if}
          {#if testResult}
            <div class="test-result" class:test-result--ok={testResult.startsWith('✓')} class:test-result--err={testResult.startsWith('✕')}>{testResult}</div>
          {/if}
          {#if hasConnectionUrl(form)}<p class="field-help">URL connections cannot be saved. Connect without saving, or clear the URL to save endpoint fields.</p>{/if}
        </div>
        <div class="conn-actions">
          <span class="action-hint">{busy ? 'Please wait for the current operation…' : hasConnectionUrl(form) ? 'Session-only connection' : 'Passwords are never saved'}</span>
          {#if form.id}
            <button
              type="button"
              class="btn btn--danger"
              onclick={() => {
                const cur = connection.savedConnections.find(s => s.id === form.id);
                if (cur) void handleDelete(cur);
              }}
              disabled={!nativeRuntime || busy}
            >
              Delete
            </button>
          {/if}
          <button type="button" class="btn btn--secondary" onclick={handleTest} disabled={!nativeRuntime || busy}>{isTesting ? 'Testing…' : 'Test connection'}</button>
          <button type="button" class="btn btn--secondary" onclick={handleSave} disabled={!nativeRuntime || busy || hasConnectionUrl(form)}>{isSaving ? 'Saving…' : 'Save'}</button>
          <button type="submit" class="btn btn--primary" disabled={!nativeRuntime || busy}>{isOpening ? 'Connecting…' : 'Connect'}</button>
        </div>
      </div>
    </footer>
  </form>
</div>

{#if contextMenu}
  <ContextMenu
    items={getConnectionContextMenuItems(contextMenu.item)}
    x={contextMenu.x}
    y={contextMenu.y}
    onClose={() => { contextMenu = null; }}
  />
{/if}

<style>
  .connection-page, .connection-page * { box-sizing: border-box; }
  .connection-page { display: grid; grid-template-columns: 240px minmax(0, 1fr); height: 100%; min-height: 0; overflow: hidden; background: var(--bg-primary); color: var(--text-primary); }
  button, input { font: inherit; }
  button { cursor: pointer; }
  button:disabled { cursor: not-allowed; opacity: 0.55; }
  button:focus-visible, summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
  h1, h2, h3, p { margin: 0; }
  h2 { font-size: 0.875rem; font-weight: 600; }
  .sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; border: 0; }
  .conn-sidebar { display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--bg-sidebar); border-right: 1px solid var(--border); }
  .conn-sidebar__header { padding: 24px 16px 16px; display: grid; gap: 16px; }
  .conn-sidebar__header h2 { display: flex; align-items: center; justify-content: space-between; }
  .count { font-size: 0.75rem; font-weight: 500; color: var(--text-muted); background: var(--bg-secondary); border: 1px solid var(--border); border-radius: 5px; padding: 1px 6px; }
  .conn-sidebar__new { width: 100%; }
  .conn-sidebar__list { flex: 1; min-height: 0; overflow-y: auto; padding: 0 8px 12px; }
  .conn-sidebar__item { position: relative; width: 100%; display: flex; gap: 10px; align-items: center; padding: 10px 8px; margin-bottom: 4px; text-align: left; border: 1px solid transparent; border-radius: 7px; color: var(--text-primary); background: transparent; cursor: pointer; }
  .conn-sidebar__item:hover { background: var(--bg-hover); }
  .conn-sidebar__item--active { border-color: var(--accent); background: var(--bg-hover); }
  .conn-sidebar__item-copy { flex: 1; min-width: 0; display: grid; gap: 4px; }
  .conn-sidebar__item-delete { display: none; align-items: center; justify-content: center; width: 22px; height: 22px; border: none; border-radius: 4px; background: transparent; color: var(--text-muted); font-size: 0.75rem; cursor: pointer; flex-shrink: 0; transition: all 0.1s ease; }
  .conn-sidebar__item:hover .conn-sidebar__item-delete,
  .conn-sidebar__item:focus-within .conn-sidebar__item-delete { display: flex; }
  .conn-sidebar__item-delete:hover { background: rgba(239, 68, 68, 0.18); color: #ef4444; }
  .conn-sidebar__item-name { font-size: 0.8125rem; font-weight: 600; overflow-wrap: anywhere; }
  .conn-sidebar__item-detail { font-size: 0.6875rem; line-height: 1.5; color: var(--text-muted); overflow-wrap: anywhere; }
  .sidebar-empty { padding: 16px 8px; font-size: 0.8125rem; line-height: 1.6; }
  .sidebar-empty p { font-weight: 500; margin-bottom: 4px; }
  .sidebar-empty span, .sidebar-footnote { color: var(--text-muted); font-size: 0.75rem; }
  .sidebar-footnote { border-top: 1px solid var(--border); padding: 16px; line-height: 1.5; }
  .conn-main { min-width: 0; min-height: 0; display: flex; flex-direction: column; overflow: hidden; }
  .conn-scroll { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; scrollbar-gutter: stable; }
  .conn-content { max-width: 1156px; margin: 0 auto; padding: 24px 28px; }
  .page-heading { margin-bottom: 16px; }
  .eyebrow { text-transform: uppercase; letter-spacing: 0.1em; font-size: 0.6875rem; font-weight: 600; color: var(--text-muted); margin-bottom: 6px; }
  h1 { font-size: 1.625rem; line-height: 1.3; font-weight: 650; letter-spacing: -0.025em; }
  .page-heading > p:last-child { color: var(--text-muted); font-size: 0.8125rem; line-height: 1.6; margin-top: 6px; }
  .connection-editor { min-width: 0; border: 0; margin: 0; padding: 0; }
  .database-picker { margin-bottom: 16px; }
  .database-picker h2 { margin-bottom: 10px; }
  .db-type-grid { display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 8px; }
  .db-type-btn { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; padding: 10px 4px; border: 1px solid var(--border); border-radius: 8px; color: var(--text-primary); background: var(--bg-secondary); font-size: 0.75rem; line-height: 1.4; }
  .db-type-btn:not(:disabled):hover { border-color: var(--accent); }
  .db-type-btn--active { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); background: var(--bg-hover); }
  .db-monogram { display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; width: 30px; height: 30px; border-radius: 7px; border: 1px solid var(--border); background: var(--bg-primary); color: var(--text-muted); font-size: 0.6875rem; letter-spacing: 0.02em; font-weight: 700; }
  .db-type-btn--active .db-monogram { color: var(--accent); }
  .configuration-layout { display: grid; grid-template-columns: minmax(0, 1fr) 260px; gap: 24px; align-items: start; }
  .config-card { min-width: 0; border: 1px solid var(--border); border-radius: 10px; background: var(--bg-secondary); overflow: hidden; }
  .config-card__header { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 10px; padding: 14px 20px; border-bottom: 1px solid var(--border); }
  .config-card__header p { margin-top: 4px; color: var(--text-muted); font-size: 0.75rem; }
  .status-badge { border: 1px solid var(--border); border-radius: 20px; padding: 4px 8px; font-size: 0.6875rem; font-weight: 500; color: var(--text-primary); background: var(--bg-primary); }
  .status-badge--experimental { border-style: dashed; }
  .config-card__body { padding: 16px 20px; }
  .experimental-notice { border-left: 3px solid var(--accent); background: var(--bg-primary); padding: 9px 12px; margin-bottom: 18px; font-size: 0.75rem; line-height: 1.6; color: var(--text-primary); }
  .form-group { min-width: 0; display: flex; flex-direction: column; gap: 6px; margin-bottom: 14px; }
  label { color: var(--text-primary); font-size: 0.75rem; font-weight: 500; }
  .optional { font-weight: 400; color: var(--text-muted); }
  input:not([type='checkbox']) { width: 100%; min-width: 0; padding: 9px 11px; background: var(--bg-input); border: 1px solid var(--border); border-radius: 6px; color: var(--text-primary); font-size: 0.8125rem; line-height: 1.4; }
  input::placeholder { color: var(--text-muted); opacity: 0.8; }
  input:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  input:disabled { opacity: 0.65; }
  input[type='checkbox'] { width: 16px; height: 16px; flex: 0 0 16px; margin: 2px 0 0; accent-color: var(--accent); }
  .form-row { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .form-row--endpoint { grid-template-columns: minmax(0, 1fr) 100px; }
  .path-input { display: flex; gap: 8px; min-width: 0; }
  .path-input input { flex: 1; }
  .field-help, .option-row p { font-size: 0.75rem; line-height: 1.6; color: var(--text-muted); overflow-wrap: anywhere; }
  .field-hint { font-size: 0.75rem; color: var(--text-muted); margin-top: 4px; line-height: 1.5; }
  .option-row { display: flex; align-items: flex-start; gap: 10px; margin-top: 4px; }
  .option-row + .ssh-section { margin-top: 16px; }
  .option-row label { cursor: pointer; }
  .option-row p { margin-top: 4px; }
  .ssh-section { border-top: 1px solid var(--border); border-bottom: 1px solid var(--border); margin-bottom: 18px; }
  .toggle-section { width: 100%; display: flex; align-items: center; gap: 8px; background: transparent; border: 0; padding: 13px 0; text-align: left; color: var(--text-primary); font-size: 0.8125rem; }
  .toggle-section__state { margin-left: auto; color: var(--text-muted); font-size: 0.75rem; }
  .subsection { padding: 4px 0 0; }
  .context-panel { min-width: 0; padding: 8px 0; }
  .context-panel > p, .context-panel details p, .preview-notice p { font-size: 0.75rem; line-height: 1.75; color: var(--text-muted); overflow-wrap: anywhere; margin-top: 8px; }
  .preview-notice { padding: 14px; margin: 18px 0; border: 1px solid var(--border); border-radius: 8px; background: var(--bg-secondary); }
  .preview-notice h3 { font-size: 0.75rem; font-weight: 600; }
  .context-panel details { border-top: 1px solid var(--border); margin-top: 18px; padding-top: 14px; }
  .context-panel summary { cursor: pointer; font-size: 0.75rem; font-weight: 500; line-height: 1.6; }
  .action-footer { flex-shrink: 0; border-top: 1px solid var(--border); background: var(--bg-primary); padding: 16px 28px; }
  .action-footer__inner { max-width: 1100px; margin: 0 auto; }
  .action-feedback { max-height: 22vh; overflow-y: auto; overflow-wrap: anywhere; }
  .action-feedback:empty { display: none; }
  .action-feedback > * { margin-bottom: 12px; }
  .test-result { border: 1px solid var(--border); border-left-width: 3px; border-radius: 6px; padding: 10px 12px; font-size: 0.8125rem; line-height: 1.6; white-space: pre-wrap; }
  .test-result--ok { border-left-color: #278052; background: var(--bg-secondary); }
  .test-result--err { border-left-color: #dc5555; background: var(--bg-secondary); }
  .conn-actions { display: flex; align-items: center; gap: 10px; }
  .action-hint { flex: 1; color: var(--text-muted); font-size: 0.75rem; line-height: 1.5; }
  .btn { padding: 9px 16px; border: 1px solid transparent; border-radius: 6px; font-size: 0.8125rem; line-height: 1.4; font-weight: 500; white-space: nowrap; }
  .btn:not(:disabled):hover { filter: brightness(0.95); }
  .btn--primary { background: var(--accent); color: #fff; }
  .btn--secondary { background: var(--bg-secondary); color: var(--text-primary); border-color: var(--border); }
  .btn--danger { background: transparent; color: #ef4444; border-color: rgba(239, 68, 68, 0.4); }
  .btn--danger:hover:not(:disabled) { background: rgba(239, 68, 68, 0.12); border-color: #ef4444; color: #ef4444; }
  @media (max-width: 1199px) {
    .configuration-layout { grid-template-columns: minmax(0, 1fr); gap: 20px; }
    .context-panel { border-top: 1px solid var(--border); padding-top: 20px; }
    .db-type-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  }
  @media (max-width: 760px) {
    .connection-page { grid-template-columns: 190px minmax(0, 1fr); }
    .conn-content { padding: 20px 16px; }
    .conn-sidebar__header { padding: 20px 12px 12px; }
    .config-card__header, .config-card__body { padding: 16px; }
    .action-footer { padding: 12px 16px; }
    .action-hint { display: none; }
    .conn-actions { justify-content: flex-end; flex-wrap: wrap; gap: 8px; }
    .btn { padding: 9px 12px; }
    .db-type-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .form-row { grid-template-columns: minmax(0, 1fr); gap: 0; }
    .form-row--endpoint { grid-template-columns: minmax(0, 1fr) 80px; gap: 8px; }
  }
  @media (max-width: 540px) {
    .connection-page { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
    .conn-sidebar { max-height: 180px; border-right: 0; border-bottom: 1px solid var(--border); }
    .conn-sidebar__header { grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 10px; padding: 12px 16px; }
    .conn-sidebar__header input { grid-column: 1 / -1; }
    .conn-sidebar__list { flex: 0 1 auto; padding-bottom: 0; }
    .sidebar-empty { padding: 0 8px 10px; }
    .sidebar-empty span, .sidebar-footnote { display: none; }
    .conn-content { padding: 20px 16px; }
    .page-heading { margin-bottom: 20px; }
    .path-input { flex-wrap: wrap; }
    .path-input input { flex-basis: 100%; }
    .action-feedback { max-height: 18vh; }
  }
</style>
