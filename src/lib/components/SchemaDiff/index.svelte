<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { schemaState, type TableColumn } from '$lib/stores/schema.svelte.ts';
  import BaseModal from '../Modal/BaseModal.svelte';

  interface Props {
    open: boolean;
    sessionId: string;
    connectionType?: string;
    onClose: () => void;
    onOpenQuery: (sql: string) => void;
  }

  let { open, sessionId, connectionType = 'generic', onClose, onOpenQuery }: Props = $props();

  let sourceTable = $state('');
  let targetTable = $state('');

  let isLoading = $state(false);
  let error = $state<string | null>(null);

  interface DiffItem {
    type: 'missing_in_target' | 'missing_in_source' | 'type_mismatch' | 'nullable_mismatch';
    column: string;
    sourceDetails?: string;
    targetDetails?: string;
  }

  let diffResults = $state<DiffItem[]>([]);
  let generatedMigrationSql = $state<string>('');
  let copied = $state(false);

  // Initialize selected tables when opening
  $effect(() => {
    if (open && schemaState.tables.length >= 2) {
      if (!sourceTable) sourceTable = schemaState.tables[0].name;
      if (!targetTable) targetTable = schemaState.tables[1].name;
    } else if (open && schemaState.tables.length === 1) {
      if (!sourceTable) sourceTable = schemaState.tables[0].name;
    }
  });

  async function compareTables() {
    if (!sourceTable || !targetTable) return;
    if (sourceTable === targetTable) {
      error = 'Please select two different tables to compare.';
      return;
    }

    isLoading = true;
    error = null;
    diffResults = [];
    generatedMigrationSql = '';

    try {
      const srcMeta = schemaState.tables.find(t => t.name === sourceTable);
      const tgtMeta = schemaState.tables.find(t => t.name === targetTable);

      const [srcCols, tgtCols] = await Promise.all([
        invoke<TableColumn[]>('list_columns', {
          sessionId,
          table: sourceTable,
          schema: srcMeta?.schema ?? null,
        }),
        invoke<TableColumn[]>('list_columns', {
          sessionId,
          table: targetTable,
          schema: tgtMeta?.schema ?? null,
        }),
      ]);

      const diffs: DiffItem[] = [];
      const migrationLines: string[] = [];

      const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
      const tgtFullName = tgtMeta?.schema
        ? `${quote}${tgtMeta.schema}${quote}.${quote}${targetTable}${quote}`
        : `${quote}${targetTable}${quote}`;

      migrationLines.push(`-- Migration script: Bring "${targetTable}" into sync with "${sourceTable}"\n`);

      const srcMap = new Map(srcCols.map(c => [c.column_name.toLowerCase(), c]));
      const tgtMap = new Map(tgtCols.map(c => [c.column_name.toLowerCase(), c]));

      // 1. Columns present in source but missing in target (ADD COLUMN)
      for (const [colName, sCol] of srcMap) {
        if (!tgtMap.has(colName)) {
          diffs.push({
            type: 'missing_in_target',
            column: sCol.column_name,
            sourceDetails: `${sCol.data_type}${sCol.nullable ? '' : ' NOT NULL'}`,
            targetDetails: 'Missing in target',
          });

          let addSql = `ALTER TABLE ${tgtFullName} ADD COLUMN ${quote}${sCol.column_name}${quote} ${sCol.data_type}`;
          if (!sCol.nullable) addSql += ' NOT NULL';
          if (sCol.has_default && sCol.default_value) addSql += ` DEFAULT ${sCol.default_value}`;
          migrationLines.push(addSql + ';');
        }
      }

      // 2. Columns present in target but missing in source (DROP COLUMN)
      for (const [colName, tCol] of tgtMap) {
        if (!srcMap.has(colName)) {
          diffs.push({
            type: 'missing_in_source',
            column: tCol.column_name,
            sourceDetails: 'Missing in source',
            targetDetails: `${tCol.data_type}`,
          });

          migrationLines.push(`-- Optional cleanup: ALTER TABLE ${tgtFullName} DROP COLUMN ${quote}${tCol.column_name}${quote};`);
        }
      }

      // 3. Columns present in both but with type or nullability mismatch
      for (const [colName, sCol] of srcMap) {
        const tCol = tgtMap.get(colName);
        if (tCol) {
          if (sCol.data_type.toLowerCase() !== tCol.data_type.toLowerCase()) {
            diffs.push({
              type: 'type_mismatch',
              column: sCol.column_name,
              sourceDetails: sCol.data_type,
              targetDetails: tCol.data_type,
            });

            if (connectionType === 'postgres') {
              migrationLines.push(`ALTER TABLE ${tgtFullName} ALTER COLUMN "${sCol.column_name}" TYPE ${sCol.data_type};`);
            } else if (connectionType === 'mysql' || connectionType === 'mariadb') {
              migrationLines.push(`ALTER TABLE ${tgtFullName} MODIFY COLUMN \`${sCol.column_name}\` ${sCol.data_type};`);
            } else {
              migrationLines.push(`-- SQLite type change requires table recreation: ${sCol.column_name} (${tCol.data_type} -> ${sCol.data_type})`);
            }
          }

          if (sCol.nullable !== tCol.nullable) {
            diffs.push({
              type: 'nullable_mismatch',
              column: sCol.column_name,
              sourceDetails: sCol.nullable ? 'NULL' : 'NOT NULL',
              targetDetails: tCol.nullable ? 'NULL' : 'NOT NULL',
            });

            if (connectionType === 'postgres') {
              const action = sCol.nullable ? 'DROP NOT NULL' : 'SET NOT NULL';
              migrationLines.push(`ALTER TABLE ${tgtFullName} ALTER COLUMN "${sCol.column_name}" ${action};`);
            }
          }
        }
      }

      diffResults = diffs;
      generatedMigrationSql = diffs.length > 0 ? migrationLines.join('\n') : '-- Schemas are identical! No migration required.';
    } catch (e) {
      error = `Comparison failed: ${String(e)}`;
    } finally {
      isLoading = false;
    }
  }

  function copySql() {
    navigator.clipboard.writeText(generatedMigrationSql);
    copied = true;
    setTimeout(() => { copied = false; }, 2000);
  }

  function openInEditor() {
    onOpenQuery(generatedMigrationSql);
    onClose();
  }
</script>

<BaseModal title="Schema Diff & Migration Generator" {open} {onClose}>
  <div class="diff-container">
    <!-- Selector Bar -->
    <div class="diff-selectors">
      <div class="diff-selector-col">
        <label for="source-table-select">Source Table (Desired Schema)</label>
        <select id="source-table-select" bind:value={sourceTable} class="diff-select">
          {#each schemaState.tables as t}
            <option value={t.name}>{t.schema ? `${t.schema}.${t.name}` : t.name}</option>
          {/each}
        </select>
      </div>

      <div class="diff-arrow">➔</div>

      <div class="diff-selector-col">
        <label for="target-table-select">Target Table (To Migrate)</label>
        <select id="target-table-select" bind:value={targetTable} class="diff-select">
          {#each schemaState.tables as t}
            <option value={t.name}>{t.schema ? `${t.schema}.${t.name}` : t.name}</option>
          {/each}
        </select>
      </div>

      <button
        class="btn btn--primary diff-compare-btn"
        onclick={compareTables}
        disabled={isLoading || !sourceTable || !targetTable}
      >
        {isLoading ? 'Comparing…' : 'Compare'}
      </button>
    </div>

    {#if error}
      <div class="alert alert--error">{error}</div>
    {/if}

    <!-- Diff Results Table -->
    {#if diffResults.length > 0}
      <div class="diff-results-wrap">
        <h4 class="diff-results-title">Differences ({diffResults.length})</h4>
        <div class="diff-table-box">
          <table class="diff-table">
            <thead>
              <tr>
                <th>Column</th>
                <th>Difference Type</th>
                <th>Source ({sourceTable})</th>
                <th>Target ({targetTable})</th>
              </tr>
            </thead>
            <tbody>
              {#each diffResults as d}
                <tr>
                  <td class="font-mono">{d.column}</td>
                  <td>
                    {#if d.type === 'missing_in_target'}
                      <span class="badge badge--add">Missing in target</span>
                    {:else if d.type === 'missing_in_source'}
                      <span class="badge badge--remove">Extra in target</span>
                    {:else if d.type === 'type_mismatch'}
                      <span class="badge badge--warn">Type mismatch</span>
                    {:else}
                      <span class="badge badge--warn">Nullability mismatch</span>
                    {/if}
                  </td>
                  <td class="font-mono text-muted">{d.sourceDetails ?? '—'}</td>
                  <td class="font-mono text-muted">{d.targetDetails ?? '—'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    {:else if generatedMigrationSql && !isLoading}
      <div class="diff-identical">
        <span>✓ Tables have identical schema structures.</span>
      </div>
    {/if}

    <!-- Generated Migration Script -->
    {#if generatedMigrationSql}
      <div class="migration-section">
        <div class="migration-header">
          <h4 class="diff-results-title">Generated Migration DDL</h4>
          <div class="migration-actions">
            <button class="btn btn--secondary btn--sm" onclick={copySql}>
              {copied ? '✓ Copied' : '📋 Copy'}
            </button>
            <button class="btn btn--primary btn--sm" onclick={openInEditor}>
              Open in Query Editor ↗
            </button>
          </div>
        </div>
        <pre class="migration-code"><code>{generatedMigrationSql}</code></pre>
      </div>
    {/if}
  </div>
</BaseModal>

<style>
  .diff-container {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    max-height: 70vh;
  }

  .diff-selectors {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    padding-bottom: 0.5rem;
    border-bottom: 1px solid var(--border, #313244);
  }

  .diff-selector-col {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .diff-selector-col label {
    font-size: 0.75rem;
    color: var(--text-muted, #9399b2);
  }

  .diff-select {
    background: var(--bg-primary, #181825);
    border: 1px solid var(--border, #313244);
    border-radius: 4px;
    color: var(--text-primary, #cdd6f4);
    padding: 6px 10px;
    font-size: 0.85rem;
    outline: none;
  }

  .diff-arrow {
    font-size: 1.1rem;
    color: var(--text-muted, #9399b2);
    padding-bottom: 6px;
  }

  .diff-compare-btn {
    white-space: nowrap;
    padding: 6px 16px;
    height: 33px;
  }

  .diff-results-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .diff-results-title {
    margin: 0;
    font-size: 0.825rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--accent, #6366f1);
  }

  .diff-table-box {
    max-height: 180px;
    overflow-y: auto;
    border: 1px solid var(--border, #313244);
    border-radius: 6px;
  }

  .diff-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.8rem;
  }

  .diff-table th {
    background: var(--bg-primary, #181825);
    padding: 6px 10px;
    text-align: left;
    border-bottom: 1px solid var(--border, #313244);
    font-weight: 600;
  }

  .diff-table td {
    padding: 6px 10px;
    border-bottom: 1px solid var(--border, #313244);
  }

  .badge {
    display: inline-block;
    padding: 1px 6px;
    border-radius: 3px;
    font-size: 0.7rem;
    font-weight: 500;
  }

  .badge--add {
    background: rgba(16, 185, 129, 0.15);
    color: #10b981;
  }

  .badge--remove {
    background: rgba(248, 113, 113, 0.15);
    color: #f87171;
  }

  .badge--warn {
    background: rgba(251, 191, 36, 0.15);
    color: #fbbf24;
  }

  .diff-identical {
    padding: 0.75rem 1rem;
    background: rgba(16, 185, 129, 0.1);
    border: 1px solid rgba(16, 185, 129, 0.2);
    border-radius: 6px;
    color: #10b981;
    font-size: 0.85rem;
    text-align: center;
  }

  .migration-section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .migration-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .migration-actions {
    display: flex;
    gap: 6px;
  }

  .migration-code {
    background: var(--bg-primary, #181825);
    border: 1px solid var(--border, #313244);
    border-radius: 6px;
    padding: 10px;
    font-family: var(--font-mono, monospace);
    font-size: 0.8rem;
    color: var(--text-primary, #cdd6f4);
    margin: 0;
    max-height: 140px;
    overflow-y: auto;
    white-space: pre-wrap;
    line-height: 1.4;
  }

  .font-mono {
    font-family: var(--font-mono, monospace);
  }

  .text-muted {
    color: var(--text-muted, #9399b2);
  }

  .alert {
    padding: 0.6rem 0.875rem;
    border-radius: 4px;
    font-size: 0.8rem;
  }

  .alert--error {
    background: rgba(248, 113, 113, 0.15);
    color: #f87171;
    border: 1px solid rgba(248, 113, 113, 0.3);
  }

  .btn {
    padding: 6px 14px;
    border-radius: 4px;
    font-size: 0.8rem;
    cursor: pointer;
    border: none;
    font-weight: 500;
  }

  .btn--sm {
    padding: 3px 8px;
    font-size: 0.75rem;
  }

  .btn--secondary {
    background: var(--bg-hover, #313244);
    color: var(--text-primary, #cdd6f4);
  }

  .btn--primary {
    background: var(--accent, #6366f1);
    color: #fff;
  }

  .btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
</style>
