<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { open } from '@tauri-apps/plugin-dialog';
  import type { QueryField } from '$lib/tableData';

  interface Props {
    sessionId: string;
    tableName: string;
    schemaName?: string;
    connectionType?: string;
    fields: QueryField[];
    onClose: () => void;
    onSuccess: () => void;
  }

  let { sessionId, tableName, schemaName, connectionType = 'generic', fields, onClose, onSuccess }: Props = $props();

  let fileContent = $state('');
  let fileName = $state('');
  let fileType = $state<'csv' | 'json'>('csv');
  let hasHeader = $state(true);
  let importMode = $state<'append' | 'truncate'>('append');

  // Parsed raw headers and rows preview
  let sourceHeaders = $state<string[]>([]);
  let previewRows = $state<string[][]>([]);
  let rawParsedRows = $state<Record<string, any>[]>([]);

  // Mapping: sourceColumn -> targetColumn
  let columnMapping = $state<Record<string, string>>({});

  let isImporting = $state(false);
  let progressText = $state<string | null>(null);
  let error = $state<string | null>(null);

  async function pickFile() {
    error = null;
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: 'Data File (CSV, JSON)', extensions: ['csv', 'json'] }],
      });
      if (!selected || typeof selected !== 'string') return;

      fileName = selected.split(/[\\/]/).pop() ?? selected;
      fileType = selected.toLowerCase().endsWith('.json') ? 'json' : 'csv';

      // Read file content via a small fetch or FileReader if possible, or read text
      // In Tauri, we can read file text or pass path. Let's read via fetch of tauri protocol or text input
      // Alternatively, we can let user paste or read via a simple FileReader with input[type=file]
    } catch (e) {
      error = String(e);
    }
  }

  function handleFileInput(e: Event) {
    const input = e.target as HTMLInputElement;
    if (!input.files || input.files.length === 0) return;
    const file = input.files[0];
    fileName = file.name;
    fileType = file.name.toLowerCase().endsWith('.json') ? 'json' : 'csv';

    const reader = new FileReader();
    reader.onload = () => {
      fileContent = String(reader.result ?? '');
      parsePreview();
    };
    reader.readAsText(file);
  }

  function parsePreview() {
    error = null;
    sourceHeaders = [];
    previewRows = [];
    rawParsedRows = [];

    if (!fileContent.trim()) return;

    try {
      if (fileType === 'json') {
        const parsed = JSON.parse(fileContent);
        const rows = Array.isArray(parsed) ? parsed : [parsed];
        if (rows.length === 0) throw new Error('JSON array is empty');
        rawParsedRows = rows;
        sourceHeaders = Object.keys(rows[0]);
        previewRows = rows.slice(0, 5).map(r => sourceHeaders.map(h => String(r[h] ?? '')));
      } else {
        // Simple CSV parser
        const lines = fileContent.split(/\r?\n/).filter(l => l.trim().length > 0);
        if (lines.length === 0) throw new Error('CSV file is empty');

        const splitLine = (line: string) => {
          // regex to handle quotes
          const re = /(?:,|\n|^)("(?:(?:"")*[^"]*)*"|[^",\n]*|(?:\n|$))/g;
          const result: string[] = [];
          let match;
          while ((match = re.exec(line)) !== null) {
            let val = match[1] ?? '';
            if (val.startsWith('"') && val.endsWith('"')) {
              val = val.slice(1, -1).replace(/""/g, '"');
            }
            result.push(val);
            if (match.index + match[0].length >= line.length) break;
          }
          return result;
        };

        const allRows = lines.map(splitLine);
        if (hasHeader) {
          sourceHeaders = allRows[0];
          previewRows = allRows.slice(1, 6);
          rawParsedRows = allRows.slice(1).map(row => {
            const obj: Record<string, string> = {};
            sourceHeaders.forEach((h, idx) => {
              obj[h] = row[idx] ?? '';
            });
            return obj;
          });
        } else {
          sourceHeaders = allRows[0].map((_, idx) => `Column ${idx + 1}`);
          previewRows = allRows.slice(0, 5);
          rawParsedRows = allRows.map(row => {
            const obj: Record<string, string> = {};
            sourceHeaders.forEach((h, idx) => {
              obj[h] = row[idx] ?? '';
            });
            return obj;
          });
        }
      }

      // Auto-map matching columns
      const mapping: Record<string, string> = {};
      for (const h of sourceHeaders) {
        const lowerH = h.toLowerCase().trim();
        const matched = fields.find(f => f.name.toLowerCase() === lowerH);
        if (matched) {
          mapping[h] = matched.name;
        } else {
          mapping[h] = ''; // skip
        }
      }
      columnMapping = mapping;
    } catch (e) {
      error = `Parse error: ${String(e)}`;
    }
  }

  async function executeImport() {
    if (rawParsedRows.length === 0 || isImporting) return;
    isImporting = true;
    error = null;
    progressText = 'Starting import…';

    const quote = connectionType === 'mysql' || connectionType === 'mariadb' ? '`' : '"';
    const fullName = schemaName ? `${quote}${schemaName}${quote}.${quote}${tableName}${quote}` : `${quote}${tableName}${quote}`;

    try {
      if (importMode === 'truncate') {
        progressText = 'Truncating target table…';
        const truncSql = connectionType === 'sqlite' ? `DELETE FROM ${fullName};` : `TRUNCATE TABLE ${fullName};`;
        await invoke('execute_query', { sessionId, sql: truncSql });
      }

      // Identify mapped columns
      const activePairs = Object.entries(columnMapping).filter(([_, target]) => !!target);
      if (activePairs.length === 0) {
        throw new Error('No columns are mapped to import.');
      }

      const targetColNames = activePairs.map(([_, target]) => `${quote}${target}${quote}`).join(', ');

      // Batch insert in chunks of 50
      const chunkSize = 50;
      let inserted = 0;

      for (let i = 0; i < rawParsedRows.length; i += chunkSize) {
        const chunk = rawParsedRows.slice(i, i + chunkSize);
        progressText = `Importing rows ${i + 1} to ${Math.min(i + chunkSize, rawParsedRows.length)} of ${rawParsedRows.length}…`;

        const valuesClauses = chunk.map(row => {
          const rowVals = activePairs.map(([src]) => {
            const val = row[src];
            if (val === undefined || val === null || val === '') return 'NULL';
            if (typeof val === 'number') return String(val);
            if (typeof val === 'boolean') return val ? 'TRUE' : 'FALSE';
            return `'${String(val).replace(/'/g, "''")}'`;
          });
          return `(${rowVals.join(', ')})`;
        });

        const insertSql = `INSERT INTO ${fullName} (${targetColNames}) VALUES ${valuesClauses.join(',\n')};`;
        await invoke('execute_query', { sessionId, sql: insertSql });
        inserted += chunk.length;
      }

      progressText = `Successfully imported ${inserted} rows!`;
      setTimeout(() => {
        onSuccess();
        onClose();
      }, 700);
    } catch (e) {
      error = `Import failed: ${String(e)}`;
    } finally {
      isImporting = false;
    }
  }
</script>

<div class="modal-backdrop" role="presentation">
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <div class="import-modal" role="dialog" aria-modal="true" aria-labelledby="import-title">
    <div class="modal-header">
      <h3 id="import-title" class="modal-title">Import Data into {tableName}</h3>
      <button class="modal-close" onclick={onClose} disabled={isImporting} aria-label="Close">✕</button>
    </div>

    <div class="modal-content">
      {#if error}
        <div class="alert alert--error" role="alert">{error}</div>
      {/if}
      {#if progressText}
        <div class="alert alert--info" role="status">{progressText}</div>
      {/if}

      <!-- Step 1: File selection -->
      <div class="import-section">
        <span class="section-title">1. Select File</span>
        <div class="file-picker-row">
          <input
            type="file"
            accept=".csv,.json"
            onchange={handleFileInput}
            disabled={isImporting}
            id="import-file-input"
            class="file-input"
          />
          {#if fileName}
            <span class="file-badge font-mono">{fileName} ({fileType.toUpperCase()})</span>
          {/if}
        </div>
        {#if fileType === 'csv'}
          <label class="checkbox-label">
            <input type="checkbox" bind:checked={hasHeader} onchange={parsePreview} disabled={isImporting} />
            <span>First row contains column headers</span>
          </label>
        {/if}
      </div>

      <!-- Step 2: Column mapping & Preview -->
      {#if sourceHeaders.length > 0}
        <div class="import-section">
          <span class="section-title">2. Map Columns ({rawParsedRows.length} rows found)</span>
          <div class="mapping-table-wrap">
            <table class="mapping-table">
              <thead>
                <tr>
                  <th>Source Column</th>
                  <th>Preview (Row 1)</th>
                  <th>Target Table Column</th>
                </tr>
              </thead>
              <tbody>
                {#each sourceHeaders as header}
                  <tr>
                    <td class="font-mono">{header}</td>
                    <td class="text-muted preview-cell">{previewRows[0]?.[sourceHeaders.indexOf(header)] ?? '—'}</td>
                    <td>
                      <select bind:value={columnMapping[header]} disabled={isImporting} class="target-select">
                        <option value="">(Skip this column)</option>
                        {#each fields as field}
                          <option value={field.name}>{field.name} ({field.data_type})</option>
                        {/each}
                      </select>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>

        <!-- Step 3: Options -->
        <div class="import-section">
          <span class="section-title">3. Import Mode</span>
          <div class="radio-row">
            <label class="radio-label">
              <input type="radio" bind:group={importMode} value="append" disabled={isImporting} />
              <span>Append (insert new rows)</span>
            </label>
            <label class="radio-label radio-label--danger">
              <input type="radio" bind:group={importMode} value="truncate" disabled={isImporting} />
              <span>Truncate table first (replace all data)</span>
            </label>
          </div>
        </div>
      {/if}
    </div>

    <div class="modal-footer">
      <button class="btn btn--secondary" onclick={onClose} disabled={isImporting}>Cancel</button>
      <button
        class="btn btn--primary"
        onclick={executeImport}
        disabled={isImporting || rawParsedRows.length === 0}
      >
        {isImporting ? 'Importing…' : `Import ${rawParsedRows.length} Rows`}
      </button>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 10000;
    background: rgba(0, 0, 0, 0.6);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 1.5rem;
  }

  .import-modal {
    background: var(--bg-secondary, #1e1e2e);
    border: 1px solid var(--border, #313244);
    border-radius: 8px;
    box-shadow: 0 24px 48px rgba(0, 0, 0, 0.7);
    width: min(720px, 95vw);
    max-height: 85vh;
    display: flex;
    flex-direction: column;
    color: var(--text-primary, #cdd6f4);
    overflow: hidden;
  }

  .modal-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.875rem 1.25rem;
    border-bottom: 1px solid var(--border, #313244);
  }

  .modal-title {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
  }

  .modal-close {
    background: transparent;
    border: none;
    color: var(--text-muted, #9399b2);
    font-size: 0.9rem;
    cursor: pointer;
    padding: 2px 6px;
    border-radius: 4px;
  }

  .modal-close:hover {
    background: var(--bg-hover, #313244);
    color: var(--text-primary, #cdd6f4);
  }

  .modal-content {
    padding: 1.25rem;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  .modal-footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.75rem;
    padding: 0.875rem 1.25rem;
    border-top: 1px solid var(--border, #313244);
    background: rgba(0, 0, 0, 0.1);
  }

  .import-section {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  .section-title {
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--accent, #6366f1);
  }

  .file-picker-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .file-input {
    font-size: 0.8rem;
    color: var(--text-primary);
  }

  .file-badge {
    font-size: 0.75rem;
    background: rgba(99, 102, 241, 0.15);
    color: var(--accent, #6366f1);
    padding: 2px 8px;
    border-radius: 4px;
  }

  .checkbox-label, .radio-label {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .radio-row {
    display: flex;
    gap: 1.5rem;
  }

  .radio-label--danger {
    color: #f87171;
  }

  .mapping-table-wrap {
    max-height: 220px;
    overflow-y: auto;
    border: 1px solid var(--border, #313244);
    border-radius: 6px;
  }

  .mapping-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.8rem;
  }

  .mapping-table th {
    background: var(--bg-primary, #181825);
    padding: 6px 10px;
    text-align: left;
    border-bottom: 1px solid var(--border, #313244);
    font-weight: 600;
  }

  .mapping-table td {
    padding: 6px 10px;
    border-bottom: 1px solid var(--border, #313244);
  }

  .target-select {
    width: 100%;
    background: var(--bg-primary, #181825);
    border: 1px solid var(--border, #313244);
    color: var(--text-primary, #cdd6f4);
    padding: 4px 6px;
    border-radius: 4px;
    font-size: 0.8rem;
  }

  .preview-cell {
    max-width: 140px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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

  .alert--info {
    background: rgba(99, 102, 241, 0.15);
    color: var(--accent, #6366f1);
    border: 1px solid rgba(99, 102, 241, 0.3);
  }

  .btn {
    padding: 6px 14px;
    border-radius: 4px;
    font-size: 0.8rem;
    cursor: pointer;
    border: none;
    font-weight: 500;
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
