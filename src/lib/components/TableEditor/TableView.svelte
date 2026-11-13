<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { confirm } from '@tauri-apps/plugin-dialog';
  import { untrack } from 'svelte';
  import ExportModal from '../ExportModal/index.svelte';
  import FilterBar, { type FilterPill } from './FilterBar.svelte';
  import CellInspector from '../CellInspector/index.svelte';
  import ColumnFilterModal from './ColumnFilterModal.svelte';
  import TableProperties from './TableProperties.svelte';
  import ImportModal from '../ImportModal/index.svelte';
  import ContextMenu, { type ContextMenuItem } from '../ContextMenu/index.svelte';
  import {
    formatAsInStatement,
    formatAsMarkdownTable,
    formatAsSqlInsert,
    formatAsTsv,
    formatAsCsv,
  } from '$lib/clipboardFormats';
  import { setTabDirty, setTabBusy } from '$lib/stores/tabs.svelte.ts';
  import { loadColumns, type TableColumn } from '$lib/stores/schema.svelte.ts';
  import { selectTableSql } from '$lib/sql';
  import { canExecuteQueries } from '$lib/connectionPolicy';
  import { buildTableChanges, cellMode, parseCellValue, pageWindow, primaryKeySelectors,
    normalizeQueryFields, cellWriteRestriction, formatCellValue,
    type CellMode, type JsonValue, type QueryField, type QueryResult } from '$lib/tableData';

  interface Props {
    tabId: string;
    sessionId: string;
    tableName: string;
    schemaName?: string;
    connectionType?: string;
    readOnly?: boolean;
    initialViewMode?: 'data' | 'structure';
    onNavigateFk?: (targetTable: string, targetColumn: string, value: any, schema?: string) => void;
  }
  let { tabId, sessionId, tableName, schemaName, connectionType = 'generic', readOnly = false, initialViewMode = 'data', onNavigateFk }: Props = $props();
  let fields = $state<QueryField[]>([]);
  let columns = $state<TableColumn[]>([]);
  let relations = $state<{ from_table: string; from_column: string; to_table: string; to_column: string; schema?: string | null }[]>([]);
  let rows = $state<JsonValue[][]>([]);
  let primaryKeys = $state<string[]>([]);
  let isLoading = $state(false);
  let isApplying = $state(false);
  let isExporting = $state(false);
  let error = $state<string | null>(null);
  let showExport = $state(false);
  let showImport = $state(false);
  let page = $state(0);
  let pageSize = $state(100);
  let hasMore = $state(false);
  let selectedRows = $state<number[]>([]);
  let editedCells = $state<Record<string, JsonValue>>({});
  let deletedRows = $state<number[]>([]);
  let newRows = $state<Record<string, JsonValue>[]>([]);
  let editCell = $state<{ rowIdx: number; colIdx: number; isNew: boolean } | null>(null);
  let editValue = $state('');
  let editMode = $state<CellMode>('text');
  let activeFilters = $state<FilterPill[]>([]);
  let inspectCellModal = $state<{ rowIdx: number; colIdx: number; isNew?: boolean } | null>(null);
  let showColumnPicker = $state(false);
  let visibleColumnNames = $state<string[] | null>(null);
  let viewMode = $state<'data' | 'structure'>('data');
  let columnContextMenu = $state<{ x: number; y: number; field: QueryField; colIdx: number } | null>(null);

  $effect(() => {
    if (initialViewMode) {
      untrack(() => {
        viewMode = initialViewMode;
      });
    }
  });
  let loadGeneration = 0;
  let navigating = false;

  const busy = $derived(isLoading || isApplying || isExporting);
  const hasPendingChanges = $derived(Object.keys(editedCells).length > 0 || deletedRows.length > 0 || newRows.length > 0 || editCell !== null);
  const canWrite = $derived(!readOnly && primaryKeys.length > 0 && fields.length > 0);
  const exportSql = $derived(selectTableSql(tableName, schemaName, connectionType));
  const fkMap = $derived.by(() => {
    const map = new Map<string, { to_table: string; to_column: string; schema?: string | null }>();
    for (const rel of relations) {
      map.set(rel.from_column, rel);
    }
    return map;
  });

  $effect(() => { setTabDirty(tabId, hasPendingChanges); });
  $effect(() => { setTabBusy(tabId, busy); });
  $effect(() => {
    // Track only table identity, never pagination, loaded rows, or pending edits.
    const identity = [sessionId, tableName, schemaName] as const;
    untrack(() => { void loadData(0, pageSize, identity); });
    return () => { loadGeneration++; };
  });

  async function loadData(targetPage = page, targetSize = pageSize, identity = [sessionId, tableName, schemaName] as const) {
    const request = ++loadGeneration;
    const [sid, table, schema] = identity;
    isLoading = true;
    error = null;
    try {
      const [pks, metadata, rels] = await Promise.all([
        invoke<string[]>('get_primary_keys', { sessionId: sid, table, schema: schema ?? null }),
        loadColumns(sid, table, schema),
        invoke<{ from_table: string; from_column: string; to_table: string; to_column: string; schema?: string | null }[]>('list_relations', { sessionId: sid, table, schema: schema ?? null }).catch(() => []),
      ]);
      const result = await invoke<QueryResult>('select_top', {
        sessionId: sid,
        params: { table, schema: schema ?? null, offset: targetPage * targetSize, limit: targetSize + 1,
          order_by: pks.map(field => ({ field, direction: 'ASC' })),
          filters: activeFilters.map((p, i) => ({
            field: p.field,
            operator: p.operator,
            value: ['is_null', 'is_not_null'].includes(p.operator) ? null : p.value,
            connector: i < activeFilters.length - 1 ? p.connector : null,
          })),
          select_columns: null },
      });
      if (request !== loadGeneration) return;
      const window = pageWindow(result.rows, targetSize);
      primaryKeys = pks;
      columns = metadata;
      relations = rels;
      fields = normalizeQueryFields(result.fields, metadata);
      rows = window.rows;
      hasMore = window.hasMore;
      page = targetPage;
      pageSize = targetSize;
      selectedRows = [];
    } catch (e) {
      if (request === loadGeneration) error = String(e);
    } finally {
      if (request === loadGeneration) isLoading = false;
    }
  }

  async function navigate(targetPage: number, targetSize = pageSize) {
    if (busy || navigating) return;
    navigating = true;
    try {
      if (hasPendingChanges && !await confirm('Discard pending changes before loading another page?', { title: 'Unsaved changes', kind: 'warning' })) return;
      discardChanges();
      await loadData(targetPage, targetSize);
    } catch (e) { error = String(e); }
    finally { navigating = false; }
  }

  function rowCanWrite(index: number) {
    if (!canWrite) return false;
    try { primaryKeySelectors(fields, rows[index], primaryKeys, connectionType); return true; }
    catch { return false; }
  }

  function cellCanWrite(rowIdx: number, colIdx: number, isNew = false) {
    const field = fields[colIdx];
    const value = isNew ? newRows[rowIdx][field.name] : displayValue(rowIdx, colIdx);
    return canWrite && !cellWriteRestriction(field, value) &&
      (isNew || (!primaryKeys.includes(field.name) && rowCanWrite(rowIdx) && !deletedRows.includes(rowIdx)));
  }

  function beginEdit(rowIdx: number, colIdx: number, isNew = false) {
    if (busy || editCell || !cellCanWrite(rowIdx, colIdx, isNew)) return;
    const value = isNew ? newRows[rowIdx][fields[colIdx].name] : displayValue(rowIdx, colIdx);
    editCell = { rowIdx, colIdx, isNew };
    editMode = cellMode(value, fields[colIdx].data_type ?? '', connectionType);
    editValue = value == null ? '' : typeof value === 'object'
      ? JSON.stringify(value, null, connectionType === 'mongodb' ? 2 : undefined)
      : String(value);
    error = null;
  }

  function commitEdit(): boolean {
    if (!editCell) return true;
    const { rowIdx, colIdx, isNew } = editCell;
    const field = fields[colIdx];
    try {
      if (!cellCanWrite(rowIdx, colIdx, isNew)) throw new Error('This cell is read-only; use SQL for changes');
      const value = parseCellValue(editValue, editMode, field.data_type ?? '', connectionType);
      const restriction = cellWriteRestriction(field, value);
      if (restriction) throw new Error(restriction);
      const metadata = columns.find(c => c.column_name === field.name);
      if (value === null && metadata && !metadata.nullable && !primaryKeys.includes(field.name)) throw new Error('This column does not allow NULL');
      if (isNew) {
        const row = { ...newRows[rowIdx] };
        if (value === undefined) delete row[field.name];
        else row[field.name] = value;
        newRows = newRows.map((r, i) => i === rowIdx ? row : r);
      } else {
        if (value === undefined) throw new Error('DEFAULT is only supported for new rows');
        const changes = { ...editedCells };
        const key = `${rowIdx},${colIdx}`;
        if (JSON.stringify(value) === JSON.stringify(rows[rowIdx][colIdx])) delete changes[key];
        else changes[key] = value;
        editedCells = changes;
      }
      editCell = null;
      error = null;
      return true;
    } catch (e) { error = String(e); return false; }
  }

  function onInspectorSave(newVal: JsonValue) {
    if (!inspectCellModal) return;
    const { rowIdx, colIdx, isNew } = inspectCellModal;
    const field = fields[colIdx];
    try {
      const restriction = cellWriteRestriction(field, newVal);
      if (restriction) throw new Error(restriction);
      if (isNew) {
        const row = { ...newRows[rowIdx] };
        if (newVal === undefined) delete row[field.name];
        else row[field.name] = newVal;
        newRows = newRows.map((r, i) => i === rowIdx ? row : r);
      } else {
        const changes = { ...editedCells };
        const key = `${rowIdx},${colIdx}`;
        if (JSON.stringify(newVal) === JSON.stringify(rows[rowIdx][colIdx])) delete changes[key];
        else changes[key] = newVal;
        editedCells = changes;
      }
      inspectCellModal = null;
      editCell = null;
      error = null;
    } catch (e) {
      error = String(e);
    }
  }

  function deleteSelectedRows() {
    if (!canWrite || busy || editCell) return;
    deletedRows = [...new Set([...deletedRows, ...selectedRows.filter(rowCanWrite)])];
    selectedRows = [];
  }

  function discardChanges() {
    if (isApplying) return;
    editedCells = {};
    deletedRows = [];
    newRows = [];
    editCell = null;
    error = null;
  }

  async function applyChanges() {
    if (!canWrite || busy || !hasPendingChanges || !commitEdit()) return;
    let changes;
    try {
      changes = buildTableChanges(tableName, schemaName, fields, rows, primaryKeys, editedCells, deletedRows, newRows, connectionType);
    } catch (e) { error = String(e); return; }
    isApplying = true;
    setTabBusy(tabId, true);
    error = null;
    try {
      await invoke<number>('apply_changes', { sessionId, table: tableName, schema: schemaName ?? null, changes });
      editedCells = {};
      deletedRows = [];
      newRows = [];
      await loadData(page);
      if (!rows.length && page > 0 && !error) await loadData(page - 1);
      if (error) error = `Changes saved, but reloading failed: ${error}`;
    } catch (e) {
      error = `Changes were not confirmed: ${String(e)}. Pending edits are retained. If the backend transaction failed, reconnect before retrying.`;
    } finally { isApplying = false; }
  }

  function displayValue(rowIdx: number, colIdx: number): JsonValue {
    const key = `${rowIdx},${colIdx}`;
    return Object.hasOwn(editedCells, key) ? editedCells[key] : rows[rowIdx][colIdx];
  }
  function formatValue(value: JsonValue | undefined) { return formatCellValue(value); }

  function cellTitle(field: QueryField, value: JsonValue | undefined) {
    return [formatCellValue(value), cellWriteRestriction(field, value)].filter(Boolean).join('\n');
  }

  let cellContextMenu = $state<{
    x: number;
    y: number;
    rowIdx: number;
    colIdx: number;
    isNew?: boolean;
  } | null>(null);

  function handleCellContextMenu(e: MouseEvent, rowIdx: number, colIdx: number, isNew = false) {
    e.preventDefault();
    e.stopPropagation();
    cellContextMenu = { x: e.clientX, y: e.clientY, rowIdx, colIdx, isNew };
  }

  function getCellContextMenuItems(): ContextMenuItem[] {
    if (!cellContextMenu) return [];
    const { rowIdx, colIdx, isNew } = cellContextMenu;
    const field = fields[colIdx];
    if (!field) return [];
    const val = isNew ? newRows[rowIdx]?.[field.name] : displayValue(rowIdx, colIdx);
    const canEdit = !isNew && cellCanWrite(rowIdx, colIdx);

    const rowObj: Record<string, JsonValue> = {};
    const rowVals = fields.map((f, idx) => {
      const v = isNew ? newRows[rowIdx]?.[f.name] : displayValue(rowIdx, idx);
      rowObj[f.name] = v;
      return v;
    });

    const items: ContextMenuItem[] = [
      {
        label: 'Inspect in Slide-over',
        icon: '⛶',
        shortcut: 'Space',
        action: () => {
          inspectCellModal = { rowIdx, colIdx, isNew };
        },
      },
    ];

    if (canEdit && !field.generated) {
      items.push({
        label: 'Set to NULL',
        icon: '∅',
        action: () => {
          const key = `${rowIdx},${colIdx}`;
          const changes = { ...editedCells };
          changes[key] = null;
          editedCells = changes;
        },
      });
    }

    if (!isNew) {
      items.push({ separator: true });
      items.push({
        label: `Filter by this value (${field.name} = ${formatValue(val)})`,
        icon: '🔍',
        action: () => {
          const operator = val === null ? 'is_null' : 'equals';
          activeFilters = [...activeFilters, {
            id: Date.now(),
            field: field.name,
            operator,
            value: val === null ? '' : String(val),
            connector: 'and',
          }];
          void loadData(0, pageSize);
        },
      });
      items.push({
        label: `Filter excluding value (${field.name} ≠ ${formatValue(val)})`,
        icon: '⊘',
        action: () => {
          const operator = val === null ? 'is_not_null' : 'not_equals';
          activeFilters = [...activeFilters, {
            id: Date.now(),
            field: field.name,
            operator,
            value: val === null ? '' : String(val),
            connector: 'and',
          }];
          void loadData(0, pageSize);
        },
      });
    }

    items.push({ separator: true });
    items.push({
      label: 'Copy Cell Value',
      icon: '📋',
      shortcut: 'Ctrl+C',
      action: () => {
        void navigator.clipboard?.writeText(val === null || val === undefined ? '' : String(val));
      },
    });
    items.push({
      label: 'Copy Column Name',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(field.name);
      },
    });
    items.push({
      label: 'Copy for IN statement',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(formatAsInStatement([val], connectionType));
      },
    });
    items.push({
      label: 'Copy as SQL INSERT',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(
          formatAsSqlInsert(tableName, fields.map(f => f.name), rowVals, schemaName, connectionType)
        );
      },
    });
    items.push({
      label: 'Copy as Markdown',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(
          formatAsMarkdownTable(fields.map(f => f.name), [rowVals])
        );
      },
    });
    items.push({
      label: 'Copy as TSV for Excel',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(
          formatAsTsv([rowVals], fields.map(f => f.name))
        );
      },
    });
    items.push({
      label: 'Copy Row as CSV',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(
          formatAsCsv([rowVals], fields.map(f => f.name))
        );
      },
    });
    items.push({
      label: 'Copy Row as JSON',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(JSON.stringify(rowObj, null, 2));
      },
    });

    if (!readOnly && !isNew && rowCanWrite(rowIdx)) {
      items.push({ separator: true });
      items.push({
        label: 'Delete Row',
        icon: '🗑',
        danger: true,
        action: () => {
          if (!deletedRows.includes(rowIdx)) {
            deletedRows = [...deletedRows, rowIdx];
          }
        },
      });
    }

    return items;
  }

  function handleHeaderContextMenu(e: MouseEvent, field: QueryField, colIdx: number) {
    e.preventDefault();
    e.stopPropagation();
    columnContextMenu = { x: e.clientX, y: e.clientY, field, colIdx };
  }

  function getColumnContextMenuItems(): ContextMenuItem[] {
    if (!columnContextMenu) return [];
    const { field, colIdx } = columnContextMenu;
    const colVals = rows.map((r) => r[colIdx]);

    return [
      {
        label: 'Copy Column Name',
        icon: '📋',
        action: () => {
          void navigator.clipboard?.writeText(field.name);
        },
      },
      {
        label: 'Copy Column Values as IN statement',
        icon: '📋',
        action: () => {
          void navigator.clipboard?.writeText(formatAsInStatement(colVals, connectionType));
        },
      },
      { separator: true },
      {
        label: `Hide Column "${field.name}"`,
        icon: '👁',
        action: () => {
          const cur = visibleColumnNames ?? fields.map((f) => f.name);
          visibleColumnNames = cur.filter((n) => n !== field.name);
        },
      },
      {
        label: 'Choose Columns…',
        icon: '⊞',
        action: () => {
          showColumnPicker = true;
        },
      },
    ];
  }
</script>

<div class="table-view">
  <div class="table-view__toolbar">
    <span class="table-view__title">{schemaName ? `${schemaName}.` : ''}{tableName}</span>
    <div class="view-mode-toggle">
      <button class="toggle-btn" class:toggle-btn--active={viewMode === 'data'} onclick={() => { viewMode = 'data'; }} title="View Data">Data</button>
      <button class="toggle-btn" class:toggle-btn--active={viewMode === 'structure'} onclick={() => { viewMode = 'structure'; }} title="View Structure / Schema">Structure</button>
    </div>
    <div class="toolbar-sep"></div>
    {#if viewMode === 'data'}
      <button class="toolbar-btn" onclick={() => navigate(page)} disabled={busy} title="Refresh" aria-label="Refresh">↺</button>
      <button class="toolbar-btn" onclick={() => { if (canWrite && !busy) newRows = [...newRows, {}]; }} disabled={!canWrite || busy || !!editCell} title="Add row" aria-label="Add row">+</button>
      <button class="toolbar-btn toolbar-btn--danger" onclick={deleteSelectedRows} disabled={!canWrite || busy || !selectedRows.length || !!editCell} title="Delete selected rows" aria-label="Delete selected rows">🗑</button>
      {#if hasPendingChanges}
        <span class="pending-badge">{Object.keys(editedCells).length + deletedRows.length + newRows.length} change(s)</span>
        <button class="toolbar-btn toolbar-btn--primary" onclick={applyChanges} disabled={busy}>✓ {isApplying ? 'Applying…' : 'Apply'}</button>
        <button class="toolbar-btn" onclick={discardChanges} disabled={busy}>✕ Discard</button>
      {/if}
      <button class="toolbar-btn" onclick={() => { showColumnPicker = true; }} disabled={busy || fields.length === 0} title="Choose columns to display" aria-label="Columns">⊞ Columns{visibleColumnNames ? ` (${visibleColumnNames.length}/${fields.length})` : ''}</button>
      <button class="toolbar-btn toolbar-btn--import" onclick={() => (showImport = true)} disabled={busy || !canWrite} title="Import data from CSV/JSON">Import</button>
      <button class="toolbar-btn toolbar-btn--export" onclick={() => (showExport = true)} disabled={busy || !canExecuteQueries(connectionType, readOnly)}>Export</button>
    {/if}
  </div>
  {#if viewMode === 'structure'}
    <TableProperties
      {sessionId}
      {tableName}
      {schemaName}
      {connectionType}
      onSwitchToData={() => { viewMode = 'data'; }}
    />
  {:else}
  {#if fields.length > 0}
    <FilterBar
      {fields}
      onApply={(pills) => {
        activeFilters = pills;
        void navigate(0);
      }}
      onClear={() => {
        activeFilters = [];
        void navigate(0);
      }}
    />
  {/if}
  {#if !isLoading && !canWrite}
    <div class="table-notice">{readOnly ? 'Read-only workspace.' : 'No primary key: table editing is disabled. Use SQL for changes.'}</div>
  {:else if !isLoading}
    <div class="table-notice">Double-click or press Enter to edit. Primary keys, generated/binary columns, and tagged cells are locked. Tagged or unsafe primary keys disable row changes.</div>
  {/if}
  {#if error}<div class="table-notice table-notice--error" role="alert">{error}</div>{/if}
  {#if editCell}
    {#if connectionType === 'mongodb' && editMode === 'json'}
      <form class="document-editor" onsubmit={(e) => { e.preventDefault(); commitEdit(); }}>
        <div class="document-editor__header">
          <label for="document-editor-value">{fields[editCell.colIdx].name} · BSON document</label>
          <span>Extended JSON · Ctrl/Cmd+Enter to apply · Esc to cancel</span>
        </div>
        <textarea id="document-editor-value" class="edit-value edit-value--document" bind:value={editValue}
          aria-label="BSON document as Extended JSON" spellcheck="false"
          onkeydown={(e) => {
            if (e.key === 'Escape') { e.preventDefault(); editCell = null; }
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); commitEdit(); }
          }}></textarea>
        <div class="document-editor__actions">
          <button class="toolbar-btn toolbar-btn--primary" type="submit">Set value</button>
          <button class="toolbar-btn" type="button" onclick={() => { editCell = null; error = null; }}>Cancel</button>
        </div>
      </form>
    {:else}
      <form class="table-view__toolbar" onsubmit={(e) => { e.preventDefault(); commitEdit(); }}>
        <label for="cell-editor-value">{fields[editCell.colIdx].name}</label>
        <select bind:value={editMode} aria-label="Value type">
          <option value="text">Text</option><option value="number">Number</option><option value="boolean">Boolean</option>
          <option value="json">JSON</option><option value="null">NULL</option>
          {#if editCell.isNew}<option value="default">DEFAULT (omit column)</option>{/if}
        </select>
        <input id="cell-editor-value" class="edit-value" bind:value={editValue} disabled={editMode === 'null' || editMode === 'default'} aria-label="Cell value" onkeydown={(e) => { if (e.key === 'Escape') { e.preventDefault(); editCell = null; } }} />
        <button class="toolbar-btn" type="button" onclick={() => { inspectCellModal = { rowIdx: editCell!.rowIdx, colIdx: editCell!.colIdx, isNew: editCell!.isNew }; }} title="Open in rich inspector">🔍 Inspector</button>
        <button class="toolbar-btn toolbar-btn--primary" type="submit">Set value</button>
        <button class="toolbar-btn" type="button" onclick={() => { editCell = null; error = null; }}>Cancel</button>
      </form>
    {/if}
  {/if}
  <div class="table-view__grid">
    {#if isLoading}<div class="table-view__loading">Loading {tableName}…</div>
    {:else}
      <div class="grid-wrapper" role="grid" aria-label={tableName}>
        <div class="grid-header" role="row">
          <div class="grid-cell grid-cell--num" role="columnheader">#</div>
          {#each fields as field, colIdx}
            {#if visibleColumnNames === null || visibleColumnNames.includes(field.name)}
              <div
                class="grid-cell grid-cell--header"
                role="columnheader"
                tabindex="-1"
                title={`${field.data_type ?? ''}${field.generated ? ' · generated (read-only)' : ''}`}
                oncontextmenu={(e) => handleHeaderContextMenu(e, field, colIdx)}
              >
                {field.name}{field.generated ? ' (generated)' : ''}
              </div>
            {/if}
          {/each}
        </div>
        <div class="grid-body">
          {#each rows as row, rowIdx}
            <div class="grid-row" class:grid-row--deleted={deletedRows.includes(rowIdx)} role="row">
              <div class="grid-cell grid-cell--num" role="gridcell">
                <input type="checkbox" aria-label="Select row {page * pageSize + rowIdx + 1}" checked={selectedRows.includes(rowIdx)} disabled={!rowCanWrite(rowIdx) || busy || deletedRows.includes(rowIdx)} onchange={(e) => { selectedRows = e.currentTarget.checked ? [...selectedRows, rowIdx] : selectedRows.filter(i => i !== rowIdx); }} />
              </div>
              {#each fields as field, colIdx}
                {#if visibleColumnNames === null || visibleColumnNames.includes(field.name)}
                  {@const value = displayValue(rowIdx, colIdx)}
                  <div class="grid-cell" class:grid-cell--edited={Object.hasOwn(editedCells, `${rowIdx},${colIdx}`)} class:grid-cell--null={value === null} class:grid-cell--locked={!cellCanWrite(rowIdx, colIdx)} role="gridcell" aria-readonly={!cellCanWrite(rowIdx, colIdx)} tabindex="0"
                    ondblclick={() => beginEdit(rowIdx, colIdx)}
                    oncontextmenu={(e) => handleCellContextMenu(e, rowIdx, colIdx, false)}
                    onkeydown={(e) => { if (e.key === 'Enter') beginEdit(rowIdx, colIdx); }} title={cellTitle(field, value)}>
                    {#if value === null}
                      <span class="null-badge">NULL</span>
                    {:else}
                      <span>{formatValue(value)}</span>
                      {#if fkMap.has(field.name) && onNavigateFk}
                        {@const rel = fkMap.get(field.name)!}
                        <button
                          class="fk-jump-btn"
                          title={`Jump to ${rel.to_table}.${rel.to_column} = ${formatValue(value)}`}
                          onclick={(e) => {
                            e.stopPropagation();
                            onNavigateFk?.(rel.to_table, rel.to_column, value, rel.schema ?? undefined);
                          }}
                          aria-label={`Jump to ${rel.to_table}`}
                        >↗</button>
                      {/if}
                    {/if}
                  </div>
                {/if}
              {/each}
            </div>
          {/each}
          {#each newRows as row, rowIdx}
            <div class="grid-row grid-row--new" role="row">
              <div class="grid-cell grid-cell--num" role="gridcell"><button class="toolbar-btn" disabled={busy || !!editCell} onclick={() => { newRows = newRows.filter((_, i) => i !== rowIdx); }} aria-label="Remove new row">×</button></div>
              {#each fields as field, colIdx}
                {#if visibleColumnNames === null || visibleColumnNames.includes(field.name)}
                  <div class="grid-cell" class:grid-cell--locked={!cellCanWrite(rowIdx, colIdx, true)} role="gridcell" aria-readonly={!cellCanWrite(rowIdx, colIdx, true)} tabindex="0" title={cellTitle(field, row[field.name])} ondblclick={() => beginEdit(rowIdx, colIdx, true)} oncontextmenu={(e) => handleCellContextMenu(e, rowIdx, colIdx, true)} onkeydown={(e) => { if (e.key === 'Enter') beginEdit(rowIdx, colIdx, true); }}>{field.generated ? 'GENERATED' : formatValue(row[field.name])}</div>
                {/if}
              {/each}
            </div>
          {/each}
          {#if !rows.length && !newRows.length}<div class="table-notice">No rows on this page.</div>{/if}
        </div>
      </div>
    {/if}
  </div>
  <div class="table-view__pagination">
    <button class="page-btn" onclick={() => navigate(page - 1)} disabled={busy || page === 0}>← Prev</button>
    <span class="page-info">{rows.length ? `Rows ${page * pageSize + 1}–${page * pageSize + rows.length}` : '0 rows'}{hasMore ? ' (more available)' : ''}</span>
    <button class="page-btn" onclick={() => navigate(page + 1)} disabled={busy || !hasMore}>Next →</button>
    <select class="page-size-select" value={pageSize} disabled={busy} aria-label="Rows per page" onchange={async (e) => {
      const select = e.currentTarget;
      const size = Number(select.value);
      select.value = String(pageSize);
      await navigate(0, size);
      select.value = String(pageSize);
    }}>
      <option value={50}>50 rows</option><option value={100}>100 rows</option><option value={500}>500 rows</option>
    </select>
  </div>
  {/if}
</div>
{#if showExport}<ExportModal {sessionId} sql={exportSql} onBusyChange={(value) => { isExporting = value; setTabBusy(tabId, value); }} onClose={() => (showExport = false)} />{/if}
{#if showImport}
  <ImportModal
    {sessionId}
    {tableName}
    {schemaName}
    {connectionType}
    {fields}
    onClose={() => { showImport = false; }}
    onSuccess={() => { void navigate(page); }}
  />
{/if}
{#if inspectCellModal}
  {@const rowIdx = inspectCellModal.rowIdx}
  {@const colIdx = inspectCellModal.colIdx}
  {@const isNew = inspectCellModal.isNew ?? false}
  {@const targetField = fields[colIdx]}
  {@const currentVal = isNew ? newRows[rowIdx]?.[targetField?.name] : displayValue(rowIdx, colIdx)}
  <CellInspector
    fieldName={targetField?.name ?? 'Cell'}
    dataType={targetField?.data_type}
    rowNumber={rowIdx + 1}
    value={currentVal}
    editable={canWrite && cellCanWrite(rowIdx, colIdx, isNew)}
    onSave={onInspectorSave}
    onClose={() => { inspectCellModal = null; }}
  />
{/if}
{#if showColumnPicker}
  <ColumnFilterModal
    columns={fields.map(f => ({ name: f.name, data_type: f.data_type, visible: visibleColumnNames === null || visibleColumnNames.includes(f.name) }))}
    onApply={(names) => {
      visibleColumnNames = names.length === fields.length ? null : names;
    }}
    onClose={() => { showColumnPicker = false; }}
  />
{/if}

{#if cellContextMenu}
  <ContextMenu
    items={getCellContextMenuItems()}
    x={cellContextMenu.x}
    y={cellContextMenu.y}
    onClose={() => { cellContextMenu = null; }}
  />
{/if}

{#if columnContextMenu}
  <ContextMenu
    items={getColumnContextMenuItems()}
    x={columnContextMenu.x}
    y={columnContextMenu.y}
    onClose={() => { columnContextMenu = null; }}
  />
{/if}

<style>
  .table-notice { padding: 0.375rem 0.75rem; font-size: 0.75rem; color: var(--text-muted); }
  .table-notice--error { color: #f87171; }
  .edit-value { flex: 1; min-width: 60px; background: var(--bg-input); color: var(--text-primary); border: 1px solid var(--border); }
  .document-editor {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }
  .document-editor__header,
  .document-editor__actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
  }
  .document-editor__header label { font-size: 0.8125rem; font-weight: 600; color: var(--text-primary); }
  .document-editor__header span { font-size: 0.75rem; color: var(--text-muted); }
  .edit-value--document {
    display: block;
    width: 100%;
    min-height: 12rem;
    max-height: 35vh;
    padding: 0.625rem;
    box-sizing: border-box;
    resize: vertical;
    white-space: pre;
    overflow: auto;
    font: 0.8125rem/1.5 monospace;
    tab-size: 2;
  }
  .document-editor__actions { justify-content: flex-end; }
  @media (max-width: 600px) {
    .document-editor__header { align-items: flex-start; flex-direction: column; gap: 0.25rem; }
    .edit-value--document { min-height: 9rem; max-height: 30vh; }
  }
  .toolbar-btn:disabled { opacity: 0.4; cursor: not-allowed; }
  .grid-cell--locked { cursor: not-allowed; }
  .table-view {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
    background: var(--bg-primary);
  }

  .table-view__toolbar {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    padding: 0.375rem 0.75rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .table-view__title {
    font-size: 0.875rem;
    font-weight: 600;
    color: var(--text-primary);
    margin-right: 0.25rem;
  }

  .fk-jump-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    margin-left: 0.375rem;
    padding: 0 0.25rem;
    background: rgba(99, 102, 241, 0.15);
    border: 1px solid rgba(99, 102, 241, 0.3);
    border-radius: 3px;
    color: var(--accent);
    font-size: 0.6875rem;
    cursor: pointer;
    line-height: 1;
    height: 16px;
    transition: all 0.1s;
  }
  .fk-jump-btn:hover {
    background: var(--accent);
    color: #ffffff;
  }

  .toolbar-sep {
    width: 1px;
    height: 18px;
    background: var(--border);
    margin: 0 0.25rem;
  }

  .view-mode-toggle {
    display: inline-flex;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 2px;
    gap: 2px;
  }
  .toggle-btn {
    padding: 0.125rem 0.5rem;
    font-size: 0.75rem;
    background: transparent;
    border: none;
    color: var(--text-muted);
    border-radius: 3px;
    cursor: pointer;
    font-weight: 500;
    transition: all 0.1s;
  }
  .toggle-btn:hover {
    color: var(--text-primary);
  }
  .toggle-btn--active {
    background: var(--accent);
    color: #fff;
  }

  .toolbar-btn {
    padding: 0.25rem 0.625rem;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.8125rem;
    cursor: pointer;
    transition: background 0.1s;
  }
  .toolbar-btn:hover { background: var(--bg-hover); }
  .toolbar-btn--primary { background: var(--accent); color: #fff; border-color: var(--accent); }
  .toolbar-btn--danger  { color: #f87171; }
  .toolbar-btn--import  { margin-left: auto; }
  .toolbar-btn--export  { margin-left: 0; }

  .pending-badge {
    font-size: 0.75rem;
    background: rgba(251,191,36,0.15);
    color: #fbbf24;
    border: 1px solid rgba(251,191,36,0.3);
    padding: 0.125rem 0.5rem;
    border-radius: 10px;
  }

  .table-view__grid {
    flex: 1;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .table-view__loading {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    color: var(--text-muted);
    font-size: 0.875rem;
  }

  .grid-wrapper {
    flex: 1;
    overflow: auto;
    display: flex;
    flex-direction: column;
  }

  .grid-header {
    display: flex;
    background: var(--bg-secondary);
    border-bottom: 2px solid var(--border);
    flex-shrink: 0;
  }

  .grid-body {
    flex: 1;
    overflow-y: auto;
  }

  .grid-row {
    display: flex;
    align-items: stretch;
    border-bottom: 1px solid var(--border-subtle);
    min-height: 32px;
  }
  .grid-row:hover { background: var(--bg-hover); }
  .grid-row--deleted { opacity: 0.4; text-decoration: line-through; }
  .grid-row--new { background: rgba(26,127,75,0.08); }

  .grid-cell {
    padding: 0 0.625rem;
    font-size: 0.8125rem;
    min-width: 100px;
    max-width: 260px;
    flex: 1;
    display: flex;
    align-items: center;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    border-right: 1px solid var(--border-subtle);
    cursor: default;
  }

  .grid-cell--num {
    min-width: 42px;
    max-width: 42px;
    color: var(--text-muted);
    justify-content: flex-end;
    flex-shrink: 0;
    font-size: 0.6875rem;
  }

  .grid-cell--header {
    font-weight: 500;
    font-size: 0.75rem;
    color: var(--text-muted);
    text-transform: uppercase;
    letter-spacing: 0.03em;
    height: 32px;
  }

  .grid-cell--edited { background: rgba(251,191,36,0.1); }
  .grid-cell--null { color: var(--text-muted); }

  .null-badge {
    font-size: 0.6875rem;
    background: rgba(255,255,255,0.08);
    padding: 0 0.25rem;
    border-radius: 3px;
    color: var(--text-muted);
  }

  .table-view__pagination {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.375rem 0.75rem;
    background: var(--bg-secondary);
    border-top: 1px solid var(--border);
    flex-shrink: 0;
  }

  .page-btn {
    padding: 0.25rem 0.75rem;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .page-btn:disabled { opacity: 0.4; cursor: not-allowed; }

  .page-info {
    font-size: 0.8125rem;
    color: var(--text-muted);
  }

  .page-size-select {
    margin-left: auto;
    padding: 0.25rem 0.5rem;
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.8125rem;
  }
</style>
