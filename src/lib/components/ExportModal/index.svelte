<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { save, confirm } from '@tauri-apps/plugin-dialog';
  import { connection } from '$lib/stores/connection.svelte.ts';
  import { canExecuteQueries } from '$lib/connectionPolicy';

  interface Props {
    sessionId: string;
    sql: string;
    onClose: () => void;
    onBusyChange?: (busy: boolean) => void;
  }

  let { sessionId, sql, onClose, onBusyChange }: Props = $props();

  let format = $state<'csv' | 'json' | 'sql'>('csv');
  let delimiter = $state(',');
  let prettyJson = $state(true);
  let filePath = $state('');
  let isExporting = $state(false);
  let result = $state<string | null>(null);
  let error = $state<string | null>(null);
  const exportAllowed = $derived(canExecuteQueries(connection.activeConfig?.connection_type ?? 'generic', connection.activeConfig?.read_only_mode ?? false));

  async function pickFile() {
    try {
      const ext = format === 'csv' ? 'csv' : (format === 'json' ? 'json' : 'sql');
      const path = await save({
        defaultPath: `export.${ext}`,
        filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
      });
      if (path) filePath = path;
    } catch (e) { error = String(e); }
  }

  async function doExport() {
    if (isExporting || connection.isExecuting || !exportAllowed) return;
    if (!filePath) { error = 'Please choose a file location'; return; }
    isExporting = true;
    onBusyChange?.(true);
    error = null;
    result = null;
    let acquired = false;

    try {
      if (!await confirm('Export reruns this SQL on the database and writes only the first result set, not a snapshot. Continue?', { title: 'Run SQL for export', kind: 'warning' })) return;
      if (connection.isExecuting) throw new Error('Another query is running; try again when it finishes');
      connection.isExecuting = true;
      acquired = true;
      let rowCount: number;
      if (format === 'csv') {
        rowCount = await invoke<number>('export_to_csv', {
          sessionId,
          sql,
          filePath,
          delimiter: delimiter.length > 0 ? delimiter[0] : ',',
        });
      } else if (format === 'json') {
        rowCount = await invoke<number>('export_to_json', {
          sessionId,
          sql,
          filePath,
          pretty: prettyJson,
        });
      } else {
        rowCount = await invoke<number>('export_to_sql', {
          sessionId,
          sql,
          filePath,
        });
      }
      result = `Exported ${rowCount.toLocaleString()} rows to ${filePath}`;
    } catch (e: any) {
      error = String(e);
    } finally {
      if (acquired) connection.isExecuting = false;
      isExporting = false;
      onBusyChange?.(false);
    }
  }

  function requestClose() { if (!isExporting) onClose(); }
</script>

<!-- Modal backdrop -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="modal-backdrop" onclick={requestClose} role="dialog" tabindex="-1" onkeydown={(e) => { if (e.key === 'Escape') requestClose(); }} aria-modal="true" aria-label="Export">
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="modal" onclick={(e) => e.stopPropagation()}>
    <div class="modal__header">
      <h2>Export Data</h2>
      <button class="modal__close" onclick={requestClose} disabled={isExporting} aria-label="Close">✕</button>
    </div>

    <div class="modal__body">
      <p class="export-notice">Export reruns the SQL and exports its first result set. It is not a snapshot of the displayed rows.</p>
      <!-- Format -->
      <div class="form-group">
        <span class="field-label">Format</span>
        <div class="radio-group">
          <label class="radio">
            <input type="radio" bind:group={format} value="csv" /> CSV
          </label>
          <label class="radio">
            <input type="radio" bind:group={format} value="json" /> JSON
          </label>
          <label class="radio">
            <input type="radio" bind:group={format} value="sql" /> SQL INSERT
          </label>
        </div>
      </div>

      {#if format === 'csv'}
        <div class="form-group">
          <label for="csv-delim">Delimiter</label>
          <select id="csv-delim" bind:value={delimiter} class="select">
            <option value=",">Comma (,)</option>
            <option value="	">Tab</option>
            <option value=";">Semicolon (;)</option>
            <option value="|">Pipe (|)</option>
          </select>
        </div>
      {:else if format === 'json'}
        <div class="form-group">
          <label class="checkbox">
            <input type="checkbox" bind:checked={prettyJson} /> Pretty print JSON
          </label>
        </div>
      {/if}

      <!-- File path -->
      <div class="form-group">
        <label for="export-file">Save to</label>
        <div class="file-row">
          <input
            id="export-file"
            type="text"
            bind:value={filePath}
            placeholder="Choose file location…"
            readonly
            class="file-input"
          />
          <button class="btn btn--secondary" onclick={pickFile}>Browse</button>
        </div>
      </div>

      {#if result}
        <div class="msg msg--success">{result}</div>
      {/if}
      {#if error}
        <div class="msg msg--error">{error}</div>
      {/if}
    </div>

    <div class="modal__footer">
      <button class="btn btn--secondary" onclick={requestClose} disabled={isExporting}>Cancel</button>
      <button class="btn btn--primary" onclick={doExport} disabled={isExporting || connection.isExecuting || !exportAllowed}>
        {isExporting ? 'Exporting…' : 'Export'}
      </button>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 500;
  }

  .modal {
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 8px;
    width: 480px;
    max-width: 95vw;
    box-shadow: 0 8px 32px rgba(0,0,0,0.4);
  }

  .modal__header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 1rem 1.25rem;
    border-bottom: 1px solid var(--border);
  }

  .modal__header h2 { font-size: 1rem; font-weight: 600; margin: 0; }

  .modal__close {
    background: none;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 1rem;
    padding: 0;
  }
  .modal__close:hover { color: var(--text-primary); }

  .modal__body {
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .modal__footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.75rem;
    padding: 0.875rem 1.25rem;
    border-top: 1px solid var(--border);
  }

  .form-group {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
  }

  label { font-size: 0.8125rem; color: var(--text-muted); font-weight: 500; }

  .radio-group { display: flex; gap: 1.25rem; }
  .radio, .checkbox {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    font-size: 0.875rem;
    color: var(--text-primary);
    cursor: pointer;
  }

  .select {
    padding: 0.5rem 0.625rem;
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.875rem;
  }

  .file-row { display: flex; gap: 0.5rem; }

  .file-input {
    flex: 1;
    padding: 0.5rem 0.625rem;
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.875rem;
    cursor: pointer;
  }

  .msg {
    padding: 0.625rem 0.75rem;
    border-radius: 4px;
    font-size: 0.875rem;
  }
  .msg--success { background: rgba(26,127,75,0.15); color: #4ade80; border: 1px solid rgba(74,222,128,0.3); }
  .msg--error   { background: rgba(185,28,28,0.15);  color: #f87171; border: 1px solid rgba(248,113,113,0.3); }

  .btn {
    padding: 0.5rem 1.125rem;
    border-radius: 4px;
    font-size: 0.875rem;
    font-weight: 500;
    cursor: pointer;
    border: none;
  }
  .btn:disabled { opacity: 0.6; cursor: not-allowed; }
  .btn--primary   { background: var(--accent); color: #fff; }
  .btn--secondary { background: var(--bg-secondary); color: var(--text-primary); border: 1px solid var(--border); }
</style>
