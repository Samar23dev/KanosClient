<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { confirm } from '@tauri-apps/plugin-dialog';
  import Editor from './Editor.svelte';
  import ResultsGrid from '../ResultsTable/ResultsGrid.svelte';
  import ExportModal from '../ExportModal/index.svelte';
  import { updateTabContent, setTabBusy } from '$lib/stores/tabs.svelte.ts';
  import { schemaState } from '$lib/stores/schema.svelte.ts';
  import { recordHistory } from '$lib/stores/history.svelte.ts';
  import { connection } from '$lib/stores/connection.svelte.ts';
  import type { QueryResult } from '$lib/tableData';
  import { canExecuteQueries } from '$lib/connectionPolicy';

  interface Props {
    tabId: string;
    theme?: 'light' | 'dark';
    sessionId: string;
    connectionId?: string;
    initialSql?: string;
    connectionType?: string;
    readOnly?: boolean;
    onHistoryEntry?: (sql: string, time: number, error?: string) => void;
  }
  let { tabId, theme = 'dark', sessionId, connectionId, initialSql = '', connectionType = 'generic', readOnly = false, onHistoryEntry }: Props = $props();
  let editorRef: { getValue: () => string; format: () => void } | null = $state(null);
  let queryResults = $state<QueryResult[]>([]);
  let resultIndex = $state(0);
  let queryError = $state<string | null>(null);
  let historyError = $state<string | null>(null);
  let isRunning = $state(false);
  let activeQueryId = $state<string | null>(null);
  let showExport = $state(false);
  let lastSql = $state('');
  const result = $derived(queryResults[resultIndex]);
  const queryAllowed = $derived(canExecuteQueries(connectionType, readOnly));
  const tableNames = $derived([...schemaState.tables, ...schemaState.views].map(t => t.name));
  const schemaColumns = $derived.by(() => {
    const map: Record<string, string[]> = {};
    for (const t of schemaState.tables) {
      if (schemaState.columnsByTable?.[t.name]) {
        map[t.name] = schemaState.columnsByTable[t.name].map(c => c.column_name);
      }
    }
    return map;
  });
  const dialectMap = { postgres: 'postgres', mysql: 'mysql', mariadb: 'mysql', sqlite: 'sqlite', sql_server: 'mssql', mongodb: 'mongodb' } as const;
  const dialect = $derived(dialectMap[connectionType as keyof typeof dialectMap] ?? 'generic');
  const editorHint = $derived(connectionType === 'mongodb'
    ? 'MongoDB commands use JSON, e.g. {"find":"collection","filter":{}} · Select only the command to run'
    : 'Ctrl/Cmd+Enter: run selection/query · Ctrl/Cmd+/: comment · Ctrl/Cmd+Shift+F: format');
  const formatLabel = $derived(connectionType === 'mongodb' ? 'Format JSON' : 'Format');

  async function cancelCurrentQuery() {
    if (!activeQueryId) return;
    try {
      await invoke('cancel_query', { queryId: activeQueryId });
    } catch (e) {
      console.error('Failed to cancel query:', e);
    }
  }

  function isPotentiallyDestructive(sql: string): boolean {
    const clean = sql.replace(/\/\*[\s\S]*?\*\/|--.*$/gm, '').trim();
    return /\b(drop\s+(table|database|schema|view)|truncate(\s+table)?|delete\s+from)\b/i.test(clean);
  }

  async function runQuery(sql: string) {
    if (isRunning || showExport || connection.isExecuting || !queryAllowed || !sql.trim()) return;
    const executedSql = sql.trim();

    if (connection.activeConfig?.environment === 'production' && isPotentiallyDestructive(executedSql)) {
      const ok = await confirm(
        `This connection is marked as PRODUCTION.\n\nYou are about to execute a potentially destructive query:\n\n${executedSql.slice(0, 160)}${executedSql.length > 160 ? '...' : ''}\n\nAre you sure you want to proceed?`,
        { title: '⚠ Production Safety Guard', kind: 'warning' }
      );
      if (!ok) return;
    }

    const executedConnection = connectionId;
    const currentQueryId = crypto.randomUUID();
    activeQueryId = currentQueryId;
    isRunning = true;
    connection.isExecuting = true;
    setTabBusy(tabId, true);
    queryError = null;
    historyError = null;
    queryResults = [];
    resultIndex = 0;
    lastSql = '';
    const start = Date.now();
    let executionError: string | undefined;
    try {
      queryResults = await invoke<QueryResult[]>('execute_query', {
        sessionId,
        sql: executedSql,
        queryId: currentQueryId,
      });
      lastSql = executedSql;
    } catch (e) {
      executionError = String(e);
      queryError = executionError;
    } finally {
      activeQueryId = null;
      const elapsed = Date.now() - start;
      try {
        await recordHistory(executedConnection, executedSql, elapsed, executionError);
        onHistoryEntry?.(executedSql, elapsed, executionError);
      } catch (e) {
        // A history failure must not turn a successful query into a query error.
        historyError = `Query finished, but history was not saved: ${String(e)}`;
      }
      isRunning = false;
      connection.isExecuting = false;
      setTabBusy(tabId, false);
    }
  }
</script>

<div class="query-tab">
  <div class="query-tab__toolbar">
    <button class="toolbar-btn toolbar-btn--primary" onclick={() => runQuery(editorRef?.getValue() ?? '')}
      disabled={isRunning || showExport || connection.isExecuting || !queryAllowed} title="Run selection or query (Ctrl/Cmd+Enter)">
      {#if isRunning}<span class="spinner"></span> Running…{:else}▶ Run{/if}
    </button>
    {#if isRunning}
      <button class="toolbar-btn toolbar-btn--danger" onclick={cancelCurrentQuery} title="Cancel running query">
        ⏹ Cancel
      </button>
    {/if}
    <button class="toolbar-btn" onclick={() => editorRef?.format()}>{formatLabel}</button>
    <span class="toolbar-hint">{readOnly ? (queryAllowed ? 'Read-only SQLite: queries allowed; writes are rejected by the native driver.' : 'Read-only remote connection: query execution is disabled.') : editorHint}</span>
  </div>
  {#if historyError}<div class="query-notice" role="alert">{historyError}</div>{/if}
  <div class="query-tab__content">
    <div class="query-tab__editor">
      <Editor bind:this={editorRef} value={initialSql} {theme} {dialect} {tableNames} schema={schemaColumns} onRun={runQuery} onChange={(sql) => updateTabContent(tabId, sql)} />
    </div>
    <div class="query-tab__results">
      {#if queryResults.length > 1}
        <select bind:value={resultIndex} aria-label="Result set">
          {#each queryResults as _, index}<option value={index}>Result {index + 1}</option>{/each}
        </select>
      {/if}
      {#if result && !result.fields.length && !isRunning}
        <div class="query-notice">Query completed · {result.affected_rows ?? result.row_count} affected rows · {result.execution_time_ms}ms</div>
      {/if}
      <ResultsGrid fields={result?.fields ?? []} rows={result?.rows ?? []} rowCount={result?.row_count ?? 0}
        executionTimeMs={result?.execution_time_ms} loading={isRunning} error={queryError ?? undefined}
        onExport={() => (showExport = true)} />
    </div>
  </div>
</div>
{#if showExport && result}
  <ExportModal {sessionId} sql={lastSql} onBusyChange={(value) => setTabBusy(tabId, value)} onClose={() => (showExport = false)} />
{/if}

<style>
  .query-notice { padding: 0.5rem 0.75rem; font-size: 0.8125rem; color: var(--text-muted); }
  .query-tab {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
  }

  .query-tab__toolbar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.375rem 0.75rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .toolbar-btn {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    padding: 0.375rem 0.875rem;
    border: none;
    border-radius: 4px;
    font-size: 0.8125rem;
    font-weight: 500;
    cursor: pointer;
    transition: filter 0.1s;
  }
  .toolbar-btn:disabled { opacity: 0.6; cursor: not-allowed; }
  .toolbar-btn:not(:disabled):hover { filter: brightness(1.15); }
  .toolbar-btn--primary { background: var(--accent); color: #fff; }
  .toolbar-btn--danger { background: #ef4444; color: #fff; }

  .toolbar-hint { font-size: 0.75rem; color: var(--text-muted); }

  .spinner {
    display: inline-block;
    width: 10px;
    height: 10px;
    border: 2px solid rgba(255,255,255,0.3);
    border-top-color: #fff;
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }

  .query-tab__content {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .query-tab__editor {
    flex: 0 0 45%;
    border-bottom: 3px solid var(--border);
    overflow: hidden;
  }

  .query-tab__results {
    flex: 1;
    overflow: hidden;
  }
</style>
