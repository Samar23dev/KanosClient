<script lang="ts">
  import { schemaState, filteredEntities, loadSchema, type TableOrView } from '$lib/stores/schema.svelte.ts';
  import { invoke } from '@tauri-apps/api/core';
  import { untrack } from 'svelte';
  import { historyState, type HistoryEntry } from '$lib/stores/history.svelte.ts';
  import { selectTableSql } from '$lib/sql';

  interface Props {
    sessionId: string;
    connectionId?: string;
    connectionType?: string;
    onOpenTable: (tableName: string, schema?: string) => void;
    onOpenQuery?: (sql: string) => void;
  }

  let { sessionId, connectionId, connectionType = 'generic', onOpenTable, onOpenQuery }: Props = $props();

  let activePanel = $state<'tables' | 'history' | 'queries'>('tables');
  let history = $state<HistoryEntry[]>([]);
  let historyError = $state<string | null>(null);
  let historyRequest = 0;
  let contextMenu = $state<{ x: number; y: number; entity: TableOrView } | null>(null);

  $effect(() => {
    if (sessionId) {
      const sid = sessionId;
      untrack(() => void loadSchema(sid));
    }
  });

  $effect(() => {
    if (activePanel === 'history') {
      historyState.revision;
      const id = connectionId;
      untrack(() => void loadHistory(id));
    }
  });

  async function loadHistory(id?: string) {
    const request = ++historyRequest;
    historyError = null;
    try {
      const entries = await invoke<HistoryEntry[]>('list_history', { connectionId: id ?? null, limit: 50 });
      if (request === historyRequest) history = entries;
    } catch (e) { if (request === historyRequest) historyError = String(e); }
  }

  function handleEntityClick(entity: TableOrView) {
    if (entity.entity_type === 'routine') return;
    onOpenTable(entity.name, entity.schema ?? undefined);
  }

  function handleEntityContextMenu(e: MouseEvent, entity: TableOrView) {
    e.preventDefault();
    contextMenu = { x: e.clientX, y: e.clientY, entity };
  }

  function copyEntityName(entity: TableOrView) {
    navigator.clipboard.writeText(entity.name);
    contextMenu = null;
  }

  function copySelectQuery(entity: TableOrView) {
    navigator.clipboard.writeText(selectTableSql(entity.name, entity.schema, connectionType, 100));
    contextMenu = null;
  }

  const entityIcon: Record<string, string> = {
    table: '⊞',
    view: '◎',
    materialized_view: '◉',
    routine: 'ƒ',
  };

  function formatTime(ts: number): string {
    return new Date(ts * 1000).toLocaleTimeString();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svelte:window onclick={() => (contextMenu = null)} onkeydown={(e) => { if (e.key === 'Escape') contextMenu = null; }} />
<div class="sidebar">
  <!-- Panel tabs -->
  <div class="sidebar__tabs" role="tablist">
    {#each ['tables', 'history', 'queries'] as panel}
      <button
        class="sidebar__tab"
        class:sidebar__tab--active={activePanel === panel}
        onclick={() => (activePanel = panel as typeof activePanel)}
        role="tab"
        aria-selected={activePanel === panel}
      >
        {panel.charAt(0).toUpperCase() + panel.slice(1)}
      </button>
    {/each}
  </div>

  <!-- Tables panel -->
  {#if activePanel === 'tables'}
    <div class="sidebar__panel">
      {#if schemaState.databases.length > 1}
        <div class="sidebar__db-row" title={schemaState.databases.join(', ')}>
          Database switching requires reconnecting.
        </div>
      {/if}

      <!-- Search + filters -->
      <div class="sidebar__search-row">
        <input
          class="sidebar__search"
          type="text"
          placeholder="Filter tables…"
          bind:value={schemaState.schemaFilter}
          aria-label="Filter entities"
        />
        <button
          class="sidebar__refresh"
          onclick={() => loadSchema(sessionId)}
          disabled={schemaState.isLoading}
          aria-label="Refresh tables and collections"
          title="Refresh tables and collections"
        >
          {schemaState.isLoading ? 'Refreshing…' : '↻ Refresh'}
        </button>
      </div>

      <div class="sidebar__type-filters">
        <label class="sidebar__filter-check">
          <input type="checkbox" bind:checked={schemaState.showTables} /> Tables
        </label>
        <label class="sidebar__filter-check">
          <input type="checkbox" bind:checked={schemaState.showViews} /> Views
        </label>
        <label class="sidebar__filter-check">
          <input type="checkbox" bind:checked={schemaState.showRoutines} /> Routines
        </label>
      </div>

      <!-- Entity list -->
      <div class="sidebar__entity-list">
        {#if schemaState.isLoading}
          <div class="sidebar__loading">Loading schema…</div>
        {:else if schemaState.error}
          <div class="sidebar__empty" role="alert">{schemaState.error}</div>
        {:else if filteredEntities().length === 0}
          <div class="sidebar__empty">No entities found</div>
        {:else}
          {#each filteredEntities() as entity (JSON.stringify([entity.schema, entity.name, entity.entity_type]))}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <button
              class="sidebar__entity"
              onclick={() => handleEntityClick(entity)}
              oncontextmenu={(e) => handleEntityContextMenu(e, entity)}
            >
              <span class="sidebar__entity-icon">{entityIcon[entity.entity_type] ?? '□'}</span>
              <span class="sidebar__entity-name">{entity.name}</span>
              {#if entity.row_count !== undefined && entity.row_count !== null}
                <span class="sidebar__entity-badge">{entity.row_count.toLocaleString()}</span>
              {/if}
            </button>
          {/each}
        {/if}
      </div>

    </div>
  {/if}

  <!-- History panel -->
  {#if activePanel === 'history'}
    <div class="sidebar__panel">
      <div class="sidebar__entity-list">
        {#if historyError}
          <div class="sidebar__empty" role="alert">{historyError}</div>
        {:else if history.length === 0}
          <div class="sidebar__empty">No query history</div>
        {:else}
          {#each history as entry (entry.id)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <button
              class="sidebar__history-item"
              class:sidebar__history-item--error={entry.had_error}
              onclick={() => onOpenQuery?.(entry.sql)}
              title={entry.sql}
            >
              <div class="sidebar__history-sql">{entry.sql.slice(0, 60)}{entry.sql.length > 60 ? '…' : ''}</div>
              <div class="sidebar__history-meta">
                <span>{formatTime(entry.executed_at)}</span>
                {#if entry.execution_time_ms}
                  <span>{entry.execution_time_ms}ms</span>
                {/if}
              </div>
            </button>
          {/each}
        {/if}
      </div>
    </div>
  {/if}

  <!-- Queries panel (placeholder) -->
  {#if activePanel === 'queries'}
    <div class="sidebar__panel">
      <div class="sidebar__empty">Saved queries coming soon</div>
    </div>
  {/if}
</div>

<!-- Context menu -->
{#if contextMenu}
  <div
    class="ctx-menu"
    style="top: {contextMenu.y}px; left: {contextMenu.x}px"
    role="menu"
  >
    <button class="ctx-menu__item" disabled={contextMenu.entity.entity_type === 'routine'} onclick={() => { handleEntityClick(contextMenu!.entity); contextMenu = null; }} role="menuitem">
      Open Table
    </button>
    <button class="ctx-menu__item" onclick={() => {
      const e = contextMenu!.entity;
      onOpenQuery?.(selectTableSql(e.name, e.schema, connectionType, 100));
      contextMenu = null;
    }} role="menuitem">
      Select Top 100
    </button>
    <div class="ctx-menu__sep"></div>
    <button class="ctx-menu__item" onclick={() => copyEntityName(contextMenu!.entity)} role="menuitem">
      Copy Name
    </button>
    <button class="ctx-menu__item" onclick={() => copySelectQuery(contextMenu!.entity)} role="menuitem">
      Copy SELECT Query
    </button>
  </div>
{/if}

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border);
    overflow: hidden;
  }

  .sidebar__tabs {
    display: flex;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .sidebar__tab {
    flex: 1;
    padding: 0.5rem;
    background: none;
    border: none;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 500;
    cursor: pointer;
    border-bottom: 2px solid transparent;
    transition: color 0.15s, border-color 0.15s;
  }
  .sidebar__tab--active {
    color: var(--accent);
    border-bottom-color: var(--accent);
  }
  .sidebar__tab:hover { color: var(--text-primary); }

  .sidebar__panel {
    display: flex;
    flex-direction: column;
    flex: 1;
    overflow: hidden;
  }

  .sidebar__db-row {
    padding: 0.5rem;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .sidebar__search-row {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    padding: 0.5rem;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .sidebar__search {
    width: 100%;
    padding: 0.375rem 0.5rem;
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.8125rem;
    box-sizing: border-box;
    outline: none;
  }
  .sidebar__search:focus { border-color: var(--accent); }

  .sidebar__type-filters {
    display: flex;
    gap: 0.5rem;
    padding: 0.375rem 0.625rem;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .sidebar__filter-check {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.75rem;
    color: var(--text-muted);
    cursor: pointer;
  }

  .sidebar__entity-list {
    flex: 1;
    overflow-y: auto;
  }

  .sidebar__loading,
  .sidebar__empty {
    padding: 1rem 0.75rem;
    font-size: 0.8125rem;
    color: var(--text-muted);
    text-align: center;
  }

  .sidebar__entity {
    width: 100%; border: none; background: none; text-align: left;
    display: flex;
    align-items: center;
    gap: 0.375rem;
    padding: 0.375rem 0.75rem;
    cursor: pointer;
    font-size: 0.8125rem;
    color: var(--text-primary);
    border-radius: 0;
  }
  .sidebar__entity:hover { background: var(--bg-hover); }
  .sidebar__entity:focus { outline: none; background: var(--bg-hover); }

  .sidebar__entity-icon { color: var(--text-muted); flex-shrink: 0; font-size: 0.875rem; }
  .sidebar__entity-name { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sidebar__entity-badge {
    font-size: 0.6875rem;
    background: rgba(255,255,255,0.08);
    color: var(--text-muted);
    padding: 0 0.25rem;
    border-radius: 8px;
    flex-shrink: 0;
  }

  .sidebar__refresh {
    flex-shrink: 0;
    padding: 0.375rem 0.5rem;
    background: var(--bg-secondary);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .sidebar__refresh:hover:not(:disabled) { background: var(--bg-hover); }
  .sidebar__refresh:disabled { opacity: 0.65; cursor: wait; }
  .sidebar__refresh:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }

  .sidebar__history-item {
    width: 100%; border: none; background: none; text-align: left; color: var(--text-primary);
    padding: 0.5rem 0.75rem;
    cursor: pointer;
    border-bottom: 1px solid var(--border-subtle);
  }
  .sidebar__history-item:hover { background: var(--bg-hover); }
  .sidebar__history-item--error .sidebar__history-sql { color: #f87171; }

  .sidebar__history-sql {
    font-size: 0.8125rem;
    font-family: monospace;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sidebar__history-meta {
    display: flex;
    gap: 0.75rem;
    font-size: 0.6875rem;
    color: var(--text-muted);
    margin-top: 0.125rem;
  }

  .ctx-menu {
    position: fixed;
    z-index: 1000;
    background: var(--bg-secondary);
    border: 1px solid var(--border);
    border-radius: 4px;
    box-shadow: 0 4px 12px rgba(0,0,0,0.3);
    min-width: 170px;
    overflow: hidden;
  }

  .ctx-menu__item {
    display: block;
    width: 100%;
    padding: 0.5rem 0.875rem;
    background: none;
    border: none;
    color: var(--text-primary);
    text-align: left;
    font-size: 0.875rem;
    cursor: pointer;
  }
  .ctx-menu__item:hover { background: var(--bg-hover); }

  .ctx-menu__sep {
    height: 1px;
    background: var(--border);
    margin: 0.25rem 0;
  }
</style>
