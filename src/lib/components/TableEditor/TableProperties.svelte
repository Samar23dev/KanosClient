<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { confirm, message } from '@tauri-apps/plugin-dialog';
  import BaseModal from '../Modal/BaseModal.svelte';
  import type { TableColumn } from '$lib/stores/schema.svelte.ts';

  interface IndexColumn {
    name: string;
    ordinal_position: number;
  }

  interface TableIndex {
    name: string;
    table: string;
    schema: string | null;
    columns: IndexColumn[];
    unique: boolean;
    primary: boolean;
  }

  export interface TableRelation {
    constraint_name?: string | null;
    from_table: string;
    from_column: string;
    to_table: string;
    to_column: string;
    schema?: string | null;
  }

  interface Props {
    sessionId: string;
    tableName: string;
    schemaName?: string;
    connectionType?: string;
    onSwitchToData: () => void;
  }

  let { sessionId, tableName, schemaName, connectionType = 'generic', onSwitchToData }: Props = $props();

  let activeTab = $state<'columns' | 'indexes' | 'relations' | 'ddl'>('columns');
  let columns = $state<TableColumn[]>([]);
  let indexes = $state<TableIndex[]>([]);
  let relations = $state<TableRelation[]>([]);
  let primaryKeys = $state<string[]>([]);
  let isLoading = $state(true);
  let error = $state<string | null>(null);
  let columnSearch = $state('');
  let copiedDdl = $state(false);

  // Add Column Modal State
  let addColModalOpen = $state(false);
  let addColName = $state('');
  let addColType = $state('TEXT');
  let addColNullable = $state(true);
  let addColDefault = $state('');
  let addColBusy = $state(false);

  // Preview DDL before execution
  let previewDdl = $state<string | null>(null);

  function openAddColModal() {
    addColName = '';
    addColType = connectionType === 'postgres' ? 'VARCHAR(255)' : 'TEXT';
    addColNullable = true;
    addColDefault = '';
    previewDdl = null;
    addColModalOpen = true;
  }

  function getAddColumnSql(): string {
    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
    const fullName = schemaName ? `${quote}${schemaName}${quote}.${quote}${tableName}${quote}` : `${quote}${tableName}${quote}`;
    let sql = `ALTER TABLE ${fullName} ADD COLUMN ${quote}${addColName.trim()}${quote} ${addColType}`;
    if (!addColNullable) sql += ' NOT NULL';
    if (addColDefault.trim()) sql += ` DEFAULT ${addColDefault.trim()}`;
    return sql + ';';
  }

  async function handleAddColumn() {
    if (!addColName.trim() || addColBusy) return;
    const sql = getAddColumnSql();
    addColBusy = true;
    try {
      await invoke('execute_query', { sessionId, sql });
      addColModalOpen = false;
      await loadStructure();
    } catch (e) {
      await message(`Failed to add column: ${String(e)}`, { title: 'Error', kind: 'error' });
    } finally {
      addColBusy = false;
    }
  }

  async function handleDropColumn(colName: string) {
    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
    const fullName = schemaName ? `${quote}${schemaName}${quote}.${quote}${tableName}${quote}` : `${quote}${tableName}${quote}`;
    const confirmed = await confirm(
      `Are you sure you want to drop column "${colName}" from table "${tableName}"? This action cannot be undone.`,
      { title: `Drop column ${colName}`, kind: 'warning' }
    );
    if (!confirmed) return;

    let sql = '';
    if (connectionType === 'sqlite') {
      sql = `ALTER TABLE ${fullName} DROP COLUMN ${quote}${colName}${quote};`;
    } else {
      sql = `ALTER TABLE ${fullName} DROP COLUMN ${quote}${colName}${quote};`;
    }

    try {
      await invoke('execute_query', { sessionId, sql });
      await loadStructure();
    } catch (e) {
      await message(`Failed to drop column: ${String(e)}`, { title: 'Error', kind: 'error' });
    }
  }

  // Load schema metadata
  $effect(() => {
    void loadStructure();
  });

  async function loadStructure() {
    isLoading = true;
    error = null;
    try {
      const [cols, idxs, pks, rels] = await Promise.all([
        invoke<TableColumn[]>('list_columns', {
          sessionId,
          table: tableName,
          schema: schemaName ?? null,
        }),
        invoke<TableIndex[]>('list_indexes', {
          sessionId,
          table: tableName,
          schema: schemaName ?? null,
        }),
        invoke<string[]>('get_primary_keys', {
          sessionId,
          table: tableName,
          schema: schemaName ?? null,
        }),
        invoke<TableRelation[]>('list_relations', {
          sessionId,
          table: tableName,
          schema: schemaName ?? null,
        }),
      ]);
      columns = cols;
      indexes = idxs;
      primaryKeys = pks;
      relations = rels;
    } catch (e) {
      error = String(e);
    } finally {
      isLoading = false;
    }
  }

  const searchedColumns = $derived(
    columns.filter(c =>
      c.column_name.toLowerCase().includes(columnSearch.trim().toLowerCase()) ||
      c.data_type.toLowerCase().includes(columnSearch.trim().toLowerCase())
    )
  );

  // Generate synthetic DDL CREATE TABLE statement from metadata
  const generatedDdl = $derived.by(() => {
    if (columns.length === 0) return `-- No columns found for ${tableName}`;
    const lines: string[] = [];
    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
    const fullName = schemaName ? `${quote}${schemaName}${quote}.${quote}${tableName}${quote}` : `${quote}${tableName}${quote}`;

    lines.push(`CREATE TABLE ${fullName} (`);
    const colDefs = columns.map(c => {
      let def = `  ${quote}${c.column_name}${quote} ${c.data_type}`;
      if (primaryKeys.includes(c.column_name) && primaryKeys.length === 1) {
        def += ' PRIMARY KEY';
      }
      if (!c.nullable && !primaryKeys.includes(c.column_name)) {
        def += ' NOT NULL';
      }
      if (c.has_default && c.default_value) {
        def += ` DEFAULT ${c.default_value}`;
      }
      if (c.generated) {
        def += ' GENERATED ALWAYS AS (...)';
      }
      return def;
    });

    if (primaryKeys.length > 1) {
      const pkCols = primaryKeys.map(k => `${quote}${k}${quote}`).join(', ');
      colDefs.push(`  PRIMARY KEY (${pkCols})`);
    }

    lines.push(colDefs.join(',\n'));
    lines.push(');');

    // Append indexes
    if (indexes.length > 0) {
      lines.push('');
      for (const idx of indexes) {
        if (idx.primary) continue; // Primary index already in CREATE TABLE
        const idxCols = idx.columns.map(col => `${quote}${col.name}${quote}`).join(', ');
        const uniqueStr = idx.unique ? 'UNIQUE ' : '';
        lines.push(`CREATE ${uniqueStr}INDEX ${quote}${idx.name}${quote} ON ${fullName} (${idxCols});`);
      }
    }

    return lines.join('\n');
  });

  function copyDdl() {
    navigator.clipboard.writeText(generatedDdl);
    copiedDdl = true;
    setTimeout(() => { copiedDdl = false; }, 2000);
  }
</script>

<div class="structure-view">
  <!-- Structure Header -->
  <div class="structure-header">
    <div class="structure-tabs">
      <button
        class="structure-tab"
        class:structure-tab--active={activeTab === 'columns'}
        onclick={() => { activeTab = 'columns'; }}
      >
        Columns ({columns.length})
      </button>
      <button
        class="structure-tab"
        class:structure-tab--active={activeTab === 'indexes'}
        onclick={() => { activeTab = 'indexes'; }}
      >
        Indexes ({indexes.length})
      </button>
      <button
        class="structure-tab"
        class:structure-tab--active={activeTab === 'relations'}
        onclick={() => { activeTab = 'relations'; }}
      >
        Relations ({relations.length})
      </button>
      <button
        class="structure-tab"
        class:structure-tab--active={activeTab === 'ddl'}
        onclick={() => { activeTab = 'ddl'; }}
      >
        DDL Schema
      </button>
    </div>

    <div class="structure-actions">
      <button class="btn btn--view-data" onclick={onSwitchToData} title="View Table Data">
        Data <span class="arrow-icon">↗</span>
      </button>
    </div>
  </div>

  {#if isLoading}
    <div class="structure-loading">Loading structure for {tableName}…</div>
  {:else if error}
    <div class="structure-error">
      <span class="error-badge">Error</span>
      <span>{error}</span>
    </div>
  {:else}
    <!-- Columns Tab -->
    {#if activeTab === 'columns'}
      <div class="tab-pane">
        <div class="pane-toolbar">
          <input
            type="text"
            class="search-input"
            placeholder="Filter columns…"
            bind:value={columnSearch}
            aria-label="Filter columns"
          />
          <span class="pane-counter">{searchedColumns.length} of {columns.length} columns</span>
          <button class="btn btn--add-col" onclick={openAddColModal}>
            ＋ Add Column
          </button>
        </div>

        <div class="structure-table-wrap">
          <table class="structure-table">
            <thead>
              <tr>
                <th class="col-num">#</th>
                <th>Column Name</th>
                <th>Data Type</th>
                <th>Nullable</th>
                <th>Default</th>
                <th>Key / Attributes</th>
                <th class="col-actions">Actions</th>
              </tr>
            </thead>
            <tbody>
              {#each searchedColumns as col (col.column_name)}
                <tr>
                  <td class="col-num">{col.ordinal_position}</td>
                  <td class="col-name font-mono">
                    {col.column_name}
                    {#if primaryKeys.includes(col.column_name)}
                      <span class="badge badge--pk" title="Primary Key">🔑 PK</span>
                    {/if}
                  </td>
                  <td>
                    <span class="badge badge--type">{col.data_type}</span>
                  </td>
                  <td>
                    {#if col.nullable}
                      <span class="text-muted">YES</span>
                    {:else}
                      <span class="badge badge--notnull">NOT NULL</span>
                    {/if}
                  </td>
                  <td class="font-mono text-muted">
                    {col.has_default && col.default_value ? col.default_value : (col.nullable ? 'NULL' : '—')}
                  </td>
                  <td>
                    {#if col.generated}
                      <span class="badge badge--generated">GENERATED</span>
                    {:else if primaryKeys.includes(col.column_name)}
                      <span class="text-muted">Primary identifier</span>
                    {:else}
                      <span class="text-muted">—</span>
                    {/if}
                  </td>
                  <td class="col-actions">
                    {#if !primaryKeys.includes(col.column_name)}
                      <button
                        class="btn-row-action btn-row-action--danger"
                        onclick={() => handleDropColumn(col.column_name)}
                        title="Drop column {col.column_name}"
                      >
                        ✕
                      </button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>

    <!-- Indexes Tab -->
    {:else if activeTab === 'indexes'}
      <div class="tab-pane">
        {#if indexes.length === 0}
          <div class="empty-state">No indexes found on table {tableName}</div>
        {:else}
          <div class="structure-table-wrap">
            <table class="structure-table">
              <thead>
                <tr>
                  <th>Index Name</th>
                  <th>Columns</th>
                  <th>Type</th>
                  <th>Unique</th>
                </tr>
              </thead>
              <tbody>
                {#each indexes as idx (idx.name)}
                  <tr>
                    <td class="font-mono">{idx.name}</td>
                    <td class="font-mono">
                      {idx.columns.map(c => c.name).join(', ')}
                    </td>
                    <td>
                      {#if idx.primary}
                        <span class="badge badge--pk">PRIMARY KEY</span>
                      {:else if idx.unique}
                        <span class="badge badge--unique">UNIQUE INDEX</span>
                      {:else}
                        <span class="badge badge--type">INDEX</span>
                      {/if}
                    </td>
                    <td>
                      {idx.unique || idx.primary ? 'YES' : 'NO'}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>

    <!-- Relations Tab -->
    {:else if activeTab === 'relations'}
      <div class="tab-pane">
        {#if relations.length === 0}
          <div class="empty-state">No foreign key relations found on {tableName}</div>
        {:else}
          <div class="structure-table-wrap">
            <table class="structure-table">
              <thead>
                <tr>
                  <th>From Column</th>
                  <th>References Table</th>
                  <th>Target Column</th>
                  <th>Constraint Name</th>
                </tr>
              </thead>
              <tbody>
                {#each relations as rel}
                  <tr>
                    <td class="font-mono font-bold text-accent">{rel.from_column}</td>
                    <td class="font-mono">{rel.to_table}</td>
                    <td class="font-mono">{rel.to_column}</td>
                    <td class="text-muted">{rel.constraint_name ?? 'FOREIGN KEY'}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </div>

    <!-- DDL Schema Tab -->
    {:else if activeTab === 'ddl'}
      <div class="tab-pane ddl-pane">
        <div class="ddl-toolbar">
          <span class="ddl-info">Generated DDL representation</span>
          <button class="btn btn--copy" onclick={copyDdl}>
            {copiedDdl ? '✓ Copied' : '📋 Copy DDL'}
          </button>
        </div>
        <pre class="ddl-code"><code>{generatedDdl}</code></pre>
      </div>
    {/if}
  {/if}
</div>

<!-- Add Column Modal with DDL preview -->
<BaseModal
  title="Add Column to {tableName}"
  open={addColModalOpen}
  onClose={() => { if (!addColBusy) addColModalOpen = false; }}
>
  <form onsubmit={(e) => { e.preventDefault(); void handleAddColumn(); }}>
    <div class="modal-form-group">
      <label for="col-name-input">Column Name</label>
      <input
        id="col-name-input"
        type="text"
        bind:value={addColName}
        disabled={addColBusy}
        placeholder="e.g. status, created_at, bio"
        required
        class="modal-input"
      />
    </div>

    <div class="modal-form-group">
      <label for="col-type-select">Data Type</label>
      <select id="col-type-select" bind:value={addColType} disabled={addColBusy} class="modal-input">
        <option value="TEXT">TEXT / VARCHAR</option>
        <option value="INTEGER">INTEGER / INT</option>
        <option value="BIGINT">BIGINT</option>
        <option value="BOOLEAN">BOOLEAN</option>
        <option value="REAL">REAL / FLOAT / DOUBLE</option>
        <option value="DATETIME">DATETIME / TIMESTAMP</option>
        <option value="BLOB">BLOB / BYTEA</option>
        <option value="JSON">JSON / JSONB</option>
      </select>
    </div>

    <div class="modal-form-group modal-form-group--checkbox">
      <label class="modal-checkbox-label">
        <input
          type="checkbox"
          bind:checked={addColNullable}
          disabled={addColBusy}
        />
        <span>Allow NULL values</span>
      </label>
    </div>

    <div class="modal-form-group">
      <label for="col-default-input">Default Value (optional)</label>
      <input
        id="col-default-input"
        type="text"
        bind:value={addColDefault}
        disabled={addColBusy}
        placeholder="e.g. 'active', 0, CURRENT_TIMESTAMP"
        class="modal-input"
      />
    </div>

    {#if addColName.trim()}
      <div class="modal-form-group">
        <label for="ddl-preview-box">Preview DDL</label>
        <pre id="ddl-preview-box" class="ddl-preview-box"><code>{getAddColumnSql()}</code></pre>
      </div>
    {/if}

    <div class="modal-actions">
      <button
        type="button"
        class="modal-btn modal-btn--secondary"
        onclick={() => { addColModalOpen = false; }}
        disabled={addColBusy}
      >
        Cancel
      </button>
      <button
        type="submit"
        class="modal-btn modal-btn--primary"
        disabled={addColBusy || !addColName.trim()}
      >
        {addColBusy ? 'Executing DDL…' : 'Execute ALTER TABLE'}
      </button>
    </div>
  </form>
</BaseModal>

<style>
  .structure-view {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-primary);
    overflow: hidden;
  }

  .structure-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.375rem 0.75rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .structure-tabs {
    display: flex;
    gap: 0.25rem;
  }

  .structure-tab {
    background: transparent;
    border: none;
    color: var(--text-muted);
    font-size: 0.8125rem;
    padding: 0.25rem 0.625rem;
    border-radius: 4px;
    cursor: pointer;
    font-weight: 500;
  }
  .structure-tab:hover {
    color: var(--text-primary);
    background: var(--bg-hover);
  }
  .structure-tab--active {
    background: var(--bg-primary);
    color: var(--accent);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.1);
  }

  .structure-actions {
    display: flex;
    gap: 0.5rem;
  }

  .btn {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.25rem 0.625rem;
    border-radius: 4px;
    font-size: 0.75rem;
    cursor: pointer;
    border: 1px solid var(--border);
    background: var(--bg-primary);
    color: var(--text-primary);
  }
  .btn:hover {
    background: var(--bg-hover);
  }
  .btn--view-data {
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 40%, var(--border));
    font-weight: 500;
  }
  .arrow-icon {
    font-size: 0.875rem;
  }

  .structure-loading,
  .empty-state {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    color: var(--text-muted);
    font-size: 0.875rem;
  }

  .structure-error {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.75rem;
    color: #f87171;
    font-size: 0.8125rem;
  }

  .tab-pane {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .pane-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.375rem 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-secondary);
  }

  .search-input {
    padding: 0.25rem 0.5rem;
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.75rem;
    width: 200px;
    outline: none;
  }
  .search-input:focus {
    border-color: var(--accent);
  }

  .pane-counter {
    font-size: 0.75rem;
    color: var(--text-muted);
  }

  .structure-table-wrap {
    flex: 1;
    overflow: auto;
  }

  .structure-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.8125rem;
    text-align: left;
  }

  .structure-table th {
    background: var(--bg-secondary);
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    padding: 0.5rem 0.75rem;
    border-bottom: 2px solid var(--border);
    position: sticky;
    top: 0;
    z-index: 1;
  }

  .structure-table td {
    padding: 0.45rem 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
    color: var(--text-primary);
  }

  .structure-table tr:hover {
    background: var(--bg-hover);
  }

  .col-num {
    width: 40px;
    color: var(--text-muted);
    text-align: right;
  }

  .font-mono {
    font-family: var(--font-mono);
  }

  .text-muted {
    color: var(--text-muted);
    font-size: 0.75rem;
  }

  .badge {
    display: inline-flex;
    align-items: center;
    padding: 0.125rem 0.375rem;
    border-radius: 3px;
    font-size: 0.6875rem;
    font-weight: 600;
  }

  .badge--pk {
    background: rgba(251, 191, 36, 0.15);
    color: #fbbf24;
    border: 1px solid rgba(251, 191, 36, 0.3);
    margin-left: 0.375rem;
  }

  .badge--type {
    background: rgba(99, 102, 241, 0.12);
    color: var(--accent);
    font-family: var(--font-mono);
  }

  .badge--unique {
    background: rgba(16, 185, 129, 0.12);
    color: #10b981;
  }

  .badge--notnull {
    background: rgba(248, 113, 113, 0.1);
    color: #f87171;
  }

  .badge--generated {
    background: rgba(168, 85, 247, 0.12);
    color: #a855f7;
  }

  .ddl-pane {
    padding: 0.75rem;
    background: var(--bg-primary);
  }

  .ddl-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 0.5rem;
  }

  .ddl-info {
    font-size: 0.75rem;
    color: var(--text-muted);
  }

  .ddl-code {
    flex: 1;
    overflow: auto;
    background: var(--bg-secondary);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 1rem;
    margin: 0;
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    color: var(--text-primary);
    line-height: 1.5;
    tab-size: 2;
  }

  .btn--add-col {
    margin-left: auto;
    background: var(--accent);
    color: #fff;
    padding: 4px 10px;
    font-size: 0.75rem;
    border-radius: 4px;
    border: none;
    cursor: pointer;
    font-weight: 500;
  }

  .btn--add-col:hover {
    filter: brightness(1.1);
  }

  .col-actions {
    text-align: center;
    width: 60px;
  }

  .btn-row-action {
    background: none;
    border: none;
    cursor: pointer;
    padding: 2px 6px;
    border-radius: 3px;
    font-size: 0.75rem;
  }

  .btn-row-action--danger {
    color: var(--text-muted);
  }

  .btn-row-action--danger:hover {
    background: rgba(248, 113, 113, 0.15);
    color: #f87171;
  }

  .ddl-preview-box {
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 8px;
    font-family: var(--font-mono);
    font-size: 0.75rem;
    color: var(--accent);
    margin: 0;
    overflow-x: auto;
  }

  .modal-form-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 0.875rem;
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
    font-size: 0.85rem;
    outline: none;
  }

  .modal-input:focus {
    border-color: var(--accent);
  }

  .modal-form-group--checkbox {
    margin-bottom: 0.875rem;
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
    margin-top: 1rem;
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
</style>
