<script lang="ts">
  import './app.css';

  import ConnectionForm from '$lib/components/ConnectionForm/index.svelte';
  import Sidebar from '$lib/components/Sidebar/index.svelte';
  import TabBar from '$lib/components/TabBar/index.svelte';
  import QueryTab from '$lib/components/QueryEditor/QueryTab.svelte';
  import TableView from '$lib/components/TableEditor/TableView.svelte';
  import Toast from '$lib/components/Toast/index.svelte';

  import { connection, disconnect } from '$lib/stores/connection.svelte.ts';
  import { tabState, closeTab, addQueryTab, addTableTab, clearTabs, loadPersistedTabs, canLeaveWorkspace, flushTabPersistence, updateTabContent } from '$lib/stores/tabs.svelte.ts';
  import { onMount } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { createNativeCloseHandler } from '$lib/nativeClose';

  import { clearSchema } from '$lib/stores/schema.svelte.ts';
  import { defaultQueryContent, isSqlWelcomeQuery } from '$lib/queryDefaults';

  let toastRef: { show: (type: 'success' | 'error' | 'warning' | 'info', message: string, duration?: number) => void } | null = $state(null);
  let theme = $state<'dark' | 'light'>('light');
  let sidebarWidth = $state(240);
  let isDragging = $state(false);

  // Toggle theme
  function toggleTheme() {
    theme = theme === 'dark' ? 'light' : 'dark';
    document.documentElement.setAttribute('data-theme', theme);
    localStorage.setItem('kanos-theme', theme);
  }

  // Restore theme on startup
  const savedTheme = localStorage.getItem('kanos-theme');
  if (savedTheme === 'dark' || savedTheme === 'light') {
    theme = savedTheme;
    document.documentElement.setAttribute('data-theme', savedTheme);
  }

  async function handleConnected(_sid: string) {
    clearTabs();
    const savedId = connection.savedConnectionId;
    const connectionType = connection.activeConfig?.connection_type ?? 'postgres';
    if (savedId) await loadPersistedTabs(savedId);
    if (!tabState.tabs.length) {
      addQueryTab(defaultQueryContent(connectionType), savedId ?? undefined);
    } else if (connectionType === 'mongodb') {
      for (const tab of tabState.tabs) {
        if (tab.type === 'query' && isSqlWelcomeQuery(tab.content)) {
          updateTabContent(tab.id, defaultQueryContent(connectionType));
        }
      }
    }
    toastRef?.show('success', 'Connected successfully');
  }

  let leaving = $state(false);
  async function handleDisconnect() {
    if (leaving) return;
    leaving = true;
    try {
      if (!await canLeaveWorkspace()) return;
      await disconnect();
      clearTabs();
      clearSchema();
    } catch (e) { toastRef?.show('error', String(e)); }
    finally { leaving = false; }
  }

  function openTable(tableName: string, schema?: string) {
    if (connection.sessionId && !tabState.isRestoring) addTableTab(tableName, schema, connection.savedConnectionId ?? undefined);
  }

  function openQuery(sql: string) {
    if (connection.sessionId && !tabState.isRestoring) addQueryTab(sql, connection.savedConnectionId ?? undefined);
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (!(e.ctrlKey || e.metaKey) || !connection.sessionId) return;
    if (e.key.toLowerCase() === 't') {
      e.preventDefault();
      openQuery('');
    }
    if (e.key.toLowerCase() === 'w') {
      e.preventDefault();
      if (tabState.activeTabId) void closeTab(tabState.activeTabId);
    }
  }


  onMount(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const nativeWindow = getCurrentWindow();
    const handler = createNativeCloseHandler({
      isLeaving: () => leaving,
      setLeaving: value => { leaving = value; },
      canLeave: async () => !connection.isConnecting && await canLeaveWorkspace(),
      flush: flushTabPersistence,
      destroy: () => nativeWindow.destroy(),
      onError: error => { toastRef?.show('error', `Could not close the window: ${String(error)}`); },
      onBlocked: () => {
        if (connection.isConnecting || tabState.isRestoring || tabState.tabs.some(t => t.isBusy)) toastRef?.show('warning', 'Wait for the current operation to finish before closing.');
      },
    });
    nativeWindow.onCloseRequested(handler).then(stop => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(error => { toastRef?.show('error', `Native close protection is unavailable: ${String(error)}`); });
    return () => { disposed = true; unlisten?.(); };
  });

  function handleBeforeUnload(e: BeforeUnloadEvent) {
    if (isTauri() && leaving) return;
    if (tabState.tabs.some(t => t.isDirty || t.isBusy)) {
      e.preventDefault();
      e.returnValue = '';
    }
  }

  // Sidebar resize
  function startSidebarDrag(e: MouseEvent) {
    isDragging = true;
    const startX = e.clientX;
    const startWidth = sidebarWidth;

    function onMove(mv: MouseEvent) {
      const delta = mv.clientX - startX;
      sidebarWidth = Math.max(160, Math.min(500, startWidth + delta));
    }

    function onUp() {
      isDragging = false;
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    }

    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svelte:window onkeydown={handleKeyDown} onbeforeunload={handleBeforeUnload} />
<div class="kanos-app">
  {#if !connection.sessionId}
    <!-- Connection screen -->
    <div class="splash-header">
      <span class="splash-logo">
        <svg width="19" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true">
          <ellipse cx="12" cy="5" rx="8" ry="3" />
          <path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3" />
        </svg>
        KanosClient
      </span>
      <button class="theme-toggle" onclick={toggleTheme} aria-label={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'} title={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}>
        {theme === 'dark' ? '☀' : '🌙'}
      </button>
    </div>
    <div class="splash-content">
      <ConnectionForm
        onConnected={handleConnected}
        toast={toastRef ?? undefined}
      />
    </div>
  {:else}
    <!-- Workspace layout -->
    <div class="workspace">
      <!-- Title bar -->
      <div class="title-bar">
        <span class="title-bar__logo">🗄 KanosClient</span>
        <span class="title-bar__sep">|</span>
        <span class="title-bar__conn">
          {connection.activeConfig?.name ?? connection.activeConfig?.host ?? 'Connected'}
        </span>
        <span class="title-bar__badge">
          {connection.activeConfig?.connection_type ?? ''}
        </span>
        <div class="title-bar__actions">
          <button class="title-btn" onclick={toggleTheme} aria-label={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'} title={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}>
            {theme === 'dark' ? '☀' : '🌙'}
          </button>
          <button class="title-btn title-btn--disconnect" onclick={handleDisconnect} disabled={leaving || tabState.tabs.some(t => t.isBusy)}>
            ⏻ Disconnect
          </button>
        </div>
      </div>

      <!-- Main area -->
      {#if connection.activeConfig?.connection_type !== 'sqlite'}
        <div class="workspace-warning" role="status">Remote database drivers are experimental and not production-ready. Verify behavior with disposable data.</div>
      {/if}
      <div class="workspace__body" inert={leaving}>
        <!-- Sidebar -->
        <aside class="workspace__sidebar" style="width: {sidebarWidth}px">
          <Sidebar
            sessionId={connection.sessionId}
            connectionType={connection.activeConfig?.connection_type ?? 'postgres'}
            connectionId={connection.savedConnectionId ?? undefined}
            onOpenTable={openTable}
            onOpenQuery={openQuery}
          />
        </aside>

        <!-- Focusable ARIA window splitter; arrow keys adjust its value. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <div
          class="sidebar-resize-handle"
          class:sidebar-resize-handle--dragging={isDragging}
          onmousedown={startSidebarDrag}
          role="separator"
          tabindex="0"
          aria-valuemin={160}
          aria-valuemax={500}
          aria-valuenow={sidebarWidth}
          onkeydown={(e) => {
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
              e.preventDefault();
              sidebarWidth = Math.max(160, Math.min(500, sidebarWidth + (e.key === 'ArrowRight' ? 10 : -10)));
            }
          }}
          aria-orientation="vertical"
          aria-label="Resize sidebar"
        ></div>

        <!-- Content area -->
        <main class="workspace__content">
          <!-- Tab bar -->
          <TabBar connectionId={connection.savedConnectionId ?? undefined} />

          <!-- Active tab content -->
          <div class="workspace__tab-content">
            {#if tabState.persistenceError}<div role="alert">{tabState.persistenceError}</div>{/if}
            {#if tabState.actionError}<div role="alert">{tabState.actionError}</div>{/if}
            {#if tabState.isRestoring}
              <div class="workspace__empty">Restoring workspace…</div>
            {:else if tabState.tabs.length === 0}
              <div class="workspace__empty">
                <p>Click + to open a new query tab, or select a table from the sidebar.</p>
              </div>
            {:else}
              {#each tabState.tabs as tab (tab.id)}
                <div class="tab-pane" class:tab-pane--active={tab.id === tabState.activeTabId}>
                  {#if tab.type === 'query'}
                    <QueryTab
                      {theme}
                      tabId={tab.id}
                      sessionId={connection.sessionId}
                      connectionId={tab.connectionId}
                      readOnly={connection.activeConfig?.read_only_mode ?? false}
                      initialSql={tab.content ?? ''}
                      connectionType={connection.activeConfig?.connection_type ?? 'postgres'}
                    />
                  {:else if tab.type === 'table'}
                    <TableView
                      tabId={tab.id}
                      readOnly={connection.activeConfig?.read_only_mode ?? false}
                      sessionId={connection.sessionId}
                      tableName={tab.tableName ?? ''}
                      schemaName={tab.schemaName}
                      connectionType={connection.activeConfig?.connection_type ?? 'postgres'}
                    />
                  {/if}
                </div>
              {/each}
            {/if}
          </div>
        </main>
      </div>
    </div>
  {/if}

  <Toast bind:this={toastRef} />
</div>

<style>
  .workspace-warning { padding: 0.375rem 0.875rem; font-size: 0.75rem; color: #fbbf24; background: var(--bg-secondary); border-bottom: 1px solid var(--border); }
  .kanos-app {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
    background: var(--bg-primary);
    color: var(--text-primary);
  }

  /* --- Connection / Splash screen --- */
  .splash-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
    min-height: 52px;
    padding: 0.75rem 1.5rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
  }

  .splash-logo {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    font-size: 1.125rem;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .splash-content {
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }

  .theme-toggle {
    background: none;
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.25rem 0.625rem;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 0.875rem;
  }
  .theme-toggle:hover { color: var(--text-primary); }

  /* --- Workspace --- */
  .workspace {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }

  .title-bar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0 0.875rem;
    height: 38px;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .title-bar__logo { font-weight: 700; font-size: 0.9375rem; }
  .title-bar__sep  { color: var(--border); }
  .title-bar__conn { font-size: 0.875rem; color: var(--text-primary); }
  .title-bar__badge {
    font-size: 0.6875rem;
    background: rgba(99,102,241,0.15);
    color: var(--accent);
    border: 1px solid rgba(99,102,241,0.3);
    padding: 0.0625rem 0.375rem;
    border-radius: 10px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .title-bar__actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-left: auto;
  }

  .title-btn {
    background: none;
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.25rem 0.625rem;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 0.8125rem;
  }
  .title-btn:hover { background: var(--bg-hover); color: var(--text-primary); }
  .title-btn--disconnect { color: #f87171; border-color: rgba(248,113,113,0.3); }
  .title-btn--disconnect:hover { background: rgba(248,113,113,0.08); }

  .workspace__body {
    flex: 1;
    display: flex;
    overflow: hidden;
  }

  .workspace__sidebar {
    flex-shrink: 0;
    overflow: hidden;
    min-width: 160px;
    max-width: 500px;
  }

  .sidebar-resize-handle {
    width: 4px;
    background: var(--border);
    cursor: col-resize;
    flex-shrink: 0;
    transition: background 0.15s;
  }
  .sidebar-resize-handle:hover,
  .sidebar-resize-handle--dragging { background: var(--accent); }

  .workspace__content {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-width: 0;
  }

  .workspace__tab-content {
    flex: 1;
    overflow: hidden;
    position: relative;
  }

  .workspace__empty {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    color: var(--text-muted);
    font-size: 0.9375rem;
  }

  .tab-pane {
    display: none;
    height: 100%;
    overflow: hidden;
  }

  .tab-pane--active {
    display: flex;
    flex-direction: column;
  }
</style>
