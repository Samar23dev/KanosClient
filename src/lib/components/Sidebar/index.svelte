<script lang="ts">
  import {
    schemaState,
    filteredEntities,
    loadSchema,
    type TableOrView,
    type TableColumn,
    type TableIndex,
  } from '$lib/stores/schema.svelte.ts';
  import { invoke } from '@tauri-apps/api/core';
  import { confirm, message } from '@tauri-apps/plugin-dialog';
  import { untrack } from 'svelte';
  import { historyState, type HistoryEntry } from '$lib/stores/history.svelte.ts';
  import { savedQueriesState, loadSavedQueries, deleteSavedQuery, type SavedQuery } from '$lib/stores/savedQueries.svelte.ts';
  import { selectTableSql } from '$lib/sql';
  import BaseModal from '../Modal/BaseModal.svelte';
  import ExportModal from '../ExportModal/index.svelte';
  import ContextMenu, { type ContextMenuItem } from '../ContextMenu/index.svelte';

  interface Props {
    sessionId: string;
    connectionId?: string;
    connectionType?: string;
    onOpenTable: (tableName: string, schema?: string, viewMode?: 'data' | 'structure') => void;
    onOpenQuery?: (sql: string) => void;
    onOpenErd?: () => void;
  }

  let { sessionId, connectionId, connectionType = 'generic', onOpenTable, onOpenQuery, onOpenErd }: Props = $props();

  let activePanel = $state<'tables' | 'history' | 'queries'>('tables');
  let history = $state<HistoryEntry[]>([]);
  let historyError = $state<string | null>(null);
  let historyRequest = 0;
  let contextMenu = $state<{ x: number; y: number; entity: TableOrView } | null>(null);
  let exportModalEntity = $state<TableOrView | null>(null);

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

  $effect(() => {
    if (activePanel === 'queries') {
      savedQueriesState.revision;
      const id = connectionId;
      untrack(() => void loadSavedQueries(id));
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

  function handleEntityClick(entity: TableOrView, viewMode: 'data' | 'structure' = 'data') {
    if (entity.entity_type === 'routine') return;
    onOpenTable(entity.name, entity.schema ?? undefined, viewMode);
  }

  function handleEntityContextMenu(e: MouseEvent, entity: TableOrView) {
    e.preventDefault();
    contextMenu = { x: e.clientX, y: e.clientY, entity };
  }

  function copyEntityName(entity: TableOrView) {
    void navigator.clipboard?.writeText(entity.name);
    contextMenu = null;
  }

  function copySelectQuery(entity: TableOrView) {
    void navigator.clipboard?.writeText(selectTableSql(entity.name, entity.schema, connectionType, 100));
    contextMenu = null;
  }

  async function openDdlQuery(entity: TableOrView) {
    contextMenu = null;
    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
    const fullName = entity.schema ? `${quote}${entity.schema}${quote}.${quote}${entity.name}${quote}` : `${quote}${entity.name}${quote}`;

    if (entity.entity_type === 'view') {
      onOpenQuery?.(`-- Definition for View: ${entity.name}\nSELECT * FROM ${fullName};`);
      return;
    }
    if (entity.entity_type === 'routine') {
      onOpenQuery?.(`-- Routine: ${entity.name}\n-- Execute or inspect routine\nSELECT * FROM ${fullName}();`);
      return;
    }

    try {
      const [cols, idxs, pks] = await Promise.all([
        invoke<TableColumn[]>('list_columns', {
          sessionId,
          table: entity.name,
          schema: entity.schema ?? null,
        }),
        invoke<TableIndex[]>('list_indexes', {
          sessionId,
          table: entity.name,
          schema: entity.schema ?? null,
        }),
        invoke<string[]>('get_primary_keys', {
          sessionId,
          table: entity.name,
          schema: entity.schema ?? null,
        }),
      ]);

      const lines: string[] = [];
      lines.push(`CREATE TABLE ${fullName} (`);
      const colDefs = cols.map(c => {
        let def = `  ${quote}${c.column_name}${quote} ${c.data_type}`;
        if (pks.includes(c.column_name) && pks.length === 1) {
          def += ' PRIMARY KEY';
        }
        if (!c.nullable && !pks.includes(c.column_name)) {
          def += ' NOT NULL';
        }
        if (c.has_default && c.default_value) {
          def += ` DEFAULT ${c.default_value}`;
        }
        return def;
      });
      if (pks.length > 1) {
        const pkCols = pks.map(k => `${quote}${k}${quote}`).join(', ');
        colDefs.push(`  PRIMARY KEY (${pkCols})`);
      }
      lines.push(colDefs.join(',\n'));
      lines.push(');');

      if (idxs && idxs.length > 0) {
        lines.push('');
        for (const idx of idxs) {
          if (idx.primary) continue;
          const idxCols = idx.columns.map((col) => `${quote}${col.name}${quote}`).join(', ');
          const uniqueStr = idx.unique ? 'UNIQUE ' : '';
          lines.push(`CREATE ${uniqueStr}INDEX ${quote}${idx.name}${quote} ON ${fullName} (${idxCols});`);
        }
      }
      onOpenQuery?.(lines.join('\n'));
    } catch (e) {
      onOpenQuery?.(`-- Could not load columns: ${String(e)}\nSELECT * FROM ${fullName} LIMIT 100;`);
    }
  }

  function getSidebarContextMenuItems(entity: TableOrView): ContextMenuItem[] {
    const isTable = entity.entity_type === 'table';
    const isRoutine = entity.entity_type === 'routine';

    const items: ContextMenuItem[] = [
      {
        label: isTable ? 'View Data' : 'View Data',
        icon: isTable ? '⊞' : '□',
        disabled: isRoutine,
        action: () => handleEntityClick(entity, 'data'),
      },
      {
        label: 'View Structure',
        icon: '⚙',
        disabled: isRoutine,
        action: () => handleEntityClick(entity, 'structure'),
      },
      {
        label: 'Export to File…',
        icon: '⇪',
        disabled: isRoutine,
        action: () => { exportModalEntity = entity; },
      },
      { separator: true },
      {
        label: 'Copy Name',
        icon: '📋',
        action: () => copyEntityName(entity),
      },
      {
        label: 'Copy SELECT Query',
        icon: '📋',
        disabled: isRoutine,
        action: () => copySelectQuery(entity),
      },
      { separator: true },
      {
        label: 'SQL: Select Top 100 Rows',
        icon: '⚡',
        disabled: isRoutine,
        action: () => onOpenQuery?.(selectTableSql(entity.name, entity.schema, connectionType, 100)),
      },
      {
        label: isRoutine ? 'SQL: View Definition' : 'SQL: View DDL / Create',
        icon: '📜',
        action: () => void openDdlQuery(entity),
      },
    ];

    if (isTable) {
      items.push({ separator: true });
      items.push({
        label: 'Rename Table…',
        icon: '✎',
        action: () => openRenameModal(entity),
      });
      items.push({
        label: 'Duplicate Table…',
        icon: '⇄',
        action: () => openDuplicateModal(entity),
      });
      items.push({ separator: true });
      items.push({
        label: 'Truncate Table…',
        icon: '⚠',
        danger: true,
        action: () => void handleTruncateTable(entity),
      });
    }

    if (isTable || entity.entity_type === 'view') {
      if (!isTable) items.push({ separator: true });
      items.push({
        label: `Drop ${entity.entity_type === 'view' ? 'View' : 'Table'}…`,
        icon: '🗑',
        danger: true,
        action: () => void handleDropEntity(entity),
      });
    }

    return items;
  }

  // Queries panel state
  let querySearch = $state('');
  let createQueryModalOpen = $state(false);
  let newQueryTitle = $state('');
  let newQuerySql = $state('');
  let queryActionBusy = $state(false);

  const filteredSavedQueries = $derived(
    savedQueriesState.queries.filter(q =>
      q.title.toLowerCase().includes(querySearch.trim().toLowerCase()) ||
      q.sql.toLowerCase().includes(querySearch.trim().toLowerCase())
    )
  );

  async function handleCreateSavedQuery() {
    if (!newQueryTitle.trim() || !newQuerySql.trim() || queryActionBusy) return;
    queryActionBusy = true;
    try {
      await invoke('save_query', {
        id: null,
        connectionId: connectionId ?? null,
        title: newQueryTitle.trim(),
        sql: newQuerySql.trim(),
      });
      createQueryModalOpen = false;
      newQueryTitle = '';
      newQuerySql = '';
      void loadSavedQueries(connectionId);
    } catch (e) {
      await message(`Failed to save query: ${String(e)}`, { title: 'Error', kind: 'error' });
    } finally {
      queryActionBusy = false;
    }
  }

  async function handleDeleteSavedQuery(e: MouseEvent, q: SavedQuery) {
    e.stopPropagation();
    const confirmed = await confirm(`Delete saved query "${q.title}"?`, {
      title: 'Delete Query',
      kind: 'warning',
    });
    if (!confirmed) return;
    try {
      await deleteSavedQuery(q.id, connectionId);
    } catch (err) {
      await message(`Failed to delete query: ${String(err)}`, { title: 'Error', kind: 'error' });
    }
  }
  // Modals state
  let renameModalOpen = $state(false);
  let duplicateModalOpen = $state(false);
  let selectedEntityForAction = $state<TableOrView | null>(null);
  let actionNewName = $state('');
  let actionWithData = $state(true);
  let actionBusy = $state(false);

  function openRenameModal(entity: TableOrView) {
    contextMenu = null;
    selectedEntityForAction = entity;
    actionNewName = entity.name;
    renameModalOpen = true;
  }

  function openDuplicateModal(entity: TableOrView) {
    contextMenu = null;
    selectedEntityForAction = entity;
    actionNewName = `${entity.name}_copy`;
    actionWithData = true;
    duplicateModalOpen = true;
  }

  async function executeRename() {
    if (!selectedEntityForAction || !actionNewName.trim() || actionBusy) return;
    actionBusy = true;
    const entity = selectedEntityForAction;
    const oldName = entity.name;
    const newName = actionNewName.trim();
    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';

    let sql = '';
    if (connectionType === 'sqlite') {
      sql = `ALTER TABLE ${quote}${oldName}${quote} RENAME TO ${quote}${newName}${quote};`;
    } else if (connectionType === 'postgres') {
      const oldFull = entity.schema ? `"${entity.schema}"."${oldName}"` : `"${oldName}"`;
      sql = `ALTER TABLE ${oldFull} RENAME TO "${newName}";`;
    } else if (connectionType === 'mysql' || connectionType === 'mariadb') {
      const oldFull = entity.schema ? `\`${entity.schema}\`.\`${oldName}\`` : `\`${oldName}\``;
      const newFull = entity.schema ? `\`${entity.schema}\`.\`${newName}\`` : `\`${newName}\``;
      sql = `RENAME TABLE ${oldFull} TO ${newFull};`;
    } else {
      sql = `ALTER TABLE "${oldName}" RENAME TO "${newName}";`;
    }

    try {
      await invoke('execute_query', { sessionId, sql });
      renameModalOpen = false;
      void loadSchema(sessionId);
    } catch (e) {
      await message(`Rename failed: ${String(e)}`, { title: 'Error', kind: 'error' });
    } finally {
      actionBusy = false;
    }
  }

  async function executeDuplicate() {
    if (!selectedEntityForAction || !actionNewName.trim() || actionBusy) return;
    actionBusy = true;
    const entity = selectedEntityForAction;
    const oldName = entity.name;
    const newName = actionNewName.trim();
    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
    const oldFull = entity.schema ? `${quote}${entity.schema}${quote}.${quote}${oldName}${quote}` : `${quote}${oldName}${quote}`;
    const newFull = entity.schema ? `${quote}${entity.schema}${quote}.${quote}${newName}${quote}` : `${quote}${newName}${quote}`;

    let sql = '';
    if (connectionType === 'sqlite' || connectionType === 'postgres') {
      if (actionWithData) {
        sql = `CREATE TABLE ${newFull} AS SELECT * FROM ${oldFull};`;
      } else {
        sql = `CREATE TABLE ${newFull} AS SELECT * FROM ${oldFull} WHERE 1=0;`;
      }
    } else if (connectionType === 'mysql' || connectionType === 'mariadb') {
      if (actionWithData) {
        sql = `CREATE TABLE ${newFull} LIKE ${oldFull};\nINSERT INTO ${newFull} SELECT * FROM ${oldFull};`;
      } else {
        sql = `CREATE TABLE ${newFull} LIKE ${oldFull};`;
      }
    } else {
      sql = `CREATE TABLE ${newFull} AS SELECT * FROM ${oldFull};`;
    }

    try {
      await invoke('execute_query', { sessionId, sql });
      duplicateModalOpen = false;
      void loadSchema(sessionId);
    } catch (e) {
      await message(`Duplicate failed: ${String(e)}`, { title: 'Error', kind: 'error' });
    } finally {
      actionBusy = false;
    }
  }

  async function handleTruncateTable(entity: TableOrView) {
    contextMenu = null;
    const isSqlite = connectionType === 'sqlite';
    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
    const fullName = entity.schema ? `${quote}${entity.schema}${quote}.${quote}${entity.name}${quote}` : `${quote}${entity.name}${quote}`;

    const confirmed = await confirm(
      `Are you sure you want to truncate table "${entity.name}"? All data will be permanently deleted.`,
      { title: `Truncate ${entity.name}`, kind: 'warning' }
    );
    if (!confirmed) return;

    const sql = isSqlite ? `DELETE FROM ${fullName};` : `TRUNCATE TABLE ${fullName};`;
    try {
      await invoke('execute_query', { sessionId, sql });
      void loadSchema(sessionId);
    } catch (e) {
      await message(`Truncate failed: ${String(e)}`, { title: 'Error', kind: 'error' });
    }
  }

  async function handleDropEntity(entity: TableOrView) {
    contextMenu = null;
    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
    const fullName = entity.schema ? `${quote}${entity.schema}${quote}.${quote}${entity.name}${quote}` : `${quote}${entity.name}${quote}`;
    const typeLabel = entity.entity_type === 'view' ? 'VIEW' : 'TABLE';

    const confirmed = await confirm(
      `Are you sure you want to DROP ${typeLabel.toLowerCase()} "${entity.name}"? This cannot be undone.`,
      { title: `Drop ${entity.name}`, kind: 'warning' }
    );
    if (!confirmed) return;

    const sql = `DROP ${typeLabel} ${fullName};`;
    try {
      await invoke('execute_query', { sessionId, sql });
      void loadSchema(sessionId);
    } catch (e) {
      await message(`Drop failed: ${String(e)}`, { title: 'Error', kind: 'error' });
    }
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
        {#if onOpenErd}
          <button
            class="sidebar__erd-btn"
            onclick={onOpenErd}
            title="Open ERD Visualizer"
          >
            ☍ ERD
          </button>
        {/if}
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

  <!-- Queries panel -->
  {#if activePanel === 'queries'}
    <div class="sidebar__panel">
      <div class="sidebar__search-row">
        <input
          class="sidebar__search"
          type="text"
          placeholder="Filter saved queries…"
          bind:value={querySearch}
          aria-label="Filter saved queries"
        />
        <button
          class="sidebar__refresh"
          onclick={() => {
            newQueryTitle = '';
            newQuerySql = 'SELECT * FROM ';
            createQueryModalOpen = true;
          }}
          title="New saved query"
        >
          ＋ New
        </button>
      </div>

      <div class="sidebar__entity-list">
        {#if savedQueriesState.isLoading}
          <div class="sidebar__loading">Loading saved queries…</div>
        {:else if savedQueriesState.error}
          <div class="sidebar__empty" role="alert">{savedQueriesState.error}</div>
        {:else if filteredSavedQueries.length === 0}
          <div class="sidebar__empty">
            {querySearch ? 'No matching saved queries' : 'No saved queries yet. Click ＋ New to create one.'}
          </div>
        {:else}
          {#each filteredSavedQueries as q (q.id)}
            <div
              class="sidebar__saved-query-item"
              role="button"
              tabindex="0"
              onclick={() => onOpenQuery?.(q.sql)}
              onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onOpenQuery?.(q.sql); } }}
              title={q.sql}
            >
              <div class="sidebar__saved-query-header">
                <span class="sidebar__saved-query-title">{q.title}</span>
                <button
                  class="sidebar__saved-query-del"
                  onclick={(e) => handleDeleteSavedQuery(e, q)}
                  title="Delete query"
                  aria-label="Delete saved query {q.title}"
                >
                  ✕
                </button>
              </div>
              <div class="sidebar__saved-query-sql">{q.sql.slice(0, 70)}{q.sql.length > 70 ? '…' : ''}</div>
            </div>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
</div>

<!-- Context menu -->
{#if contextMenu}
  <ContextMenu
    items={getSidebarContextMenuItems(contextMenu.entity)}
    x={contextMenu.x}
    y={contextMenu.y}
    onClose={() => { contextMenu = null; }}
  />
{/if}

<!-- Export Table Modal -->
{#if exportModalEntity}
  <ExportModal
    sessionId={sessionId}
    sql={selectTableSql(exportModalEntity.name, exportModalEntity.schema, connectionType)}
    onClose={() => { exportModalEntity = null; }}
  />
{/if}

<!-- Rename Table Modal -->
<BaseModal
  title="Rename Table"
  open={renameModalOpen}
  onClose={() => { if (!actionBusy) renameModalOpen = false; }}
>
  <form onsubmit={(e) => { e.preventDefault(); void executeRename(); }}>
    <div class="modal-form-group">
      <label for="rename-input">New Table Name</label>
      <input
        id="rename-input"
        type="text"
        bind:value={actionNewName}
        disabled={actionBusy}
        required
        class="modal-input"
      />
    </div>
    <div class="modal-actions">
      <button
        type="button"
        class="modal-btn modal-btn--secondary"
        onclick={() => { renameModalOpen = false; }}
        disabled={actionBusy}
      >
        Cancel
      </button>
      <button
        type="submit"
        class="modal-btn modal-btn--primary"
        disabled={actionBusy || !actionNewName.trim() || actionNewName === selectedEntityForAction?.name}
      >
        {actionBusy ? 'Renaming…' : 'Rename'}
      </button>
    </div>
  </form>
</BaseModal>

<!-- Duplicate Table Modal -->
<BaseModal
  title="Duplicate Table"
  open={duplicateModalOpen}
  onClose={() => { if (!actionBusy) duplicateModalOpen = false; }}
>
  <form onsubmit={(e) => { e.preventDefault(); void executeDuplicate(); }}>
    <div class="modal-form-group">
      <label for="duplicate-input">New Table Name</label>
      <input
        id="duplicate-input"
        type="text"
        bind:value={actionNewName}
        disabled={actionBusy}
        required
        class="modal-input"
      />
    </div>
    <div class="modal-form-group modal-form-group--checkbox">
      <label class="modal-checkbox-label">
        <input
          type="checkbox"
          bind:checked={actionWithData}
          disabled={actionBusy}
        />
        <span>Include existing table data</span>
      </label>
    </div>
    <div class="modal-actions">
      <button
        type="button"
        class="modal-btn modal-btn--secondary"
        onclick={() => { duplicateModalOpen = false; }}
        disabled={actionBusy}
      >
        Cancel
      </button>
      <button
        type="submit"
        class="modal-btn modal-btn--primary"
        disabled={actionBusy || !actionNewName.trim()}
      >
        {actionBusy ? 'Duplicating…' : 'Duplicate'}
      </button>
    </div>
  </form>
</BaseModal>

<!-- Create Saved Query Modal -->
<BaseModal
  title="Save Query"
  open={createQueryModalOpen}
  onClose={() => { if (!queryActionBusy) createQueryModalOpen = false; }}
>
  <form onsubmit={(e) => { e.preventDefault(); void handleCreateSavedQuery(); }}>
    <div class="modal-form-group">
      <label for="query-title-input">Query Title</label>
      <input
        id="query-title-input"
        type="text"
        bind:value={newQueryTitle}
        disabled={queryActionBusy}
        placeholder="e.g. Active Users Count"
        required
        class="modal-input"
      />
    </div>
    <div class="modal-form-group">
      <label for="query-sql-input">SQL Statement</label>
      <textarea
        id="query-sql-input"
        bind:value={newQuerySql}
        disabled={queryActionBusy}
        rows={4}
        required
        class="modal-input modal-textarea"
      ></textarea>
    </div>
    <div class="modal-actions">
      <button
        type="button"
        class="modal-btn modal-btn--secondary"
        onclick={() => { createQueryModalOpen = false; }}
        disabled={queryActionBusy}
      >
        Cancel
      </button>
      <button
        type="submit"
        class="modal-btn modal-btn--primary"
        disabled={queryActionBusy || !newQueryTitle.trim() || !newQuerySql.trim()}
      >
        {queryActionBusy ? 'Saving…' : 'Save Query'}
      </button>
    </div>
  </form>
</BaseModal>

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

  .sidebar__erd-btn {
    margin-left: auto;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 4px;
    font-size: 0.7rem;
    color: var(--accent);
    padding: 1px 6px;
    cursor: pointer;
    font-weight: 500;
  }

  .sidebar__erd-btn:hover {
    background: var(--bg-hover);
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

  /* Modal Form styling */
  .modal-form-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 1rem;
  }

  .modal-form-group label {
    font-size: 0.8rem;
    color: var(--text-muted);
  }

  .modal-input {
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 6px 10px;
    color: var(--text-primary);
    font-size: 0.875rem;
    outline: none;
  }

  .modal-input:focus {
    border-color: var(--accent);
  }

  .modal-form-group--checkbox {
    margin-bottom: 1.25rem;
  }

  .modal-checkbox-label {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-size: 0.85rem !important;
    color: var(--text-primary) !important;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .modal-btn {
    padding: 6px 14px;
    border-radius: 4px;
    font-size: 0.8rem;
    cursor: pointer;
    border: none;
    font-weight: 500;
  }

  .modal-btn--secondary {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .modal-btn--primary {
    background: var(--accent);
    color: #fff;
  }

  .modal-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .modal-textarea {
    font-family: var(--font-mono);
    font-size: 0.8rem;
    resize: vertical;
  }

  /* Saved queries item styling */
  .sidebar__saved-query-item {
    padding: 0.5rem 0.75rem;
    border-bottom: 1px solid var(--border);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .sidebar__saved-query-item:hover {
    background: var(--bg-hover);
  }

  .sidebar__saved-query-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .sidebar__saved-query-title {
    font-size: 0.8125rem;
    font-weight: 500;
    color: var(--text-primary);
  }

  .sidebar__saved-query-del {
    background: none;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 0.75rem;
    padding: 2px 4px;
    border-radius: 3px;
  }

  .sidebar__saved-query-del:hover {
    background: rgba(248, 113, 113, 0.15);
    color: #f87171;
  }

  .sidebar__saved-query-sql {
    font-size: 0.75rem;
    font-family: var(--font-mono);
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
