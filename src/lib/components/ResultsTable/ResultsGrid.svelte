<script lang="ts">
  import { untrack } from 'svelte';
  import { formatCellValue, type QueryField, type JsonValue } from '$lib/tableData';
  import {
    formatAsInStatement,
    formatAsMarkdownTable,
    formatAsSqlInsert,
    formatAsTsv,
    formatAsCsv,
  } from '$lib/clipboardFormats';
  import CellInspector from '../CellInspector/index.svelte';
  import ContextMenu, { type ContextMenuItem } from '../ContextMenu/index.svelte';
  interface Props {
    fields: QueryField[];
    rows: JsonValue[][];
    rowCount?: number;
    executionTimeMs?: number;
    loading?: boolean;
    error?: string;
    onExport?: () => void;
  }

  let { fields, rows, rowCount = 0, executionTimeMs, loading = false, error, onExport }: Props = $props();

  let sortField = $state<number | null>(null);
  let sortDir = $state<'asc' | 'desc'>('asc');
  let selectedRows = $state<Set<number>>(new Set());
  let contextMenu = $state<{ x: number; y: number; rowIdx: number; colIdx?: number } | null>(null);
  let columnContextMenu = $state<{ x: number; y: number; colIdx: number } | null>(null);
  let inspectCell = $state<{ rowIdx: number; colIdx: number } | null>(null);

  // Virtual scrolling
  const ROW_HEIGHT = 32;
  const VISIBLE_BUFFER = 5;
  let scrollTop = $state(0);
  let containerHeight = $state(400);
  let containerEl = $state<HTMLDivElement>();
  let headerEl = $state<HTMLDivElement>();
  let lastRowsRef: JsonValue[][] | null = null;

  // Soft-cap / Page Size controls
  let displayCap = $state<number>(1000);

  const cappedRows = $derived.by(() => {
    if (displayCap === 0 || rows.length <= displayCap) return rows;
    return rows.slice(0, displayCap);
  });

  const sortedRows = $derived.by(() => {
    const list = cappedRows;
    if (sortField === null) return list;
    return [...list].sort((a, b) => {
      const av = a[sortField!];
      const bv = b[sortField!];
      const cmp = formatValue(av).localeCompare(formatValue(bv), undefined, { numeric: true });
      return sortDir === 'asc' ? cmp : -cmp;
    });
  });

  const totalHeight = $derived(sortedRows.length * ROW_HEIGHT);
  const startIdx = $derived(Math.min(sortedRows.length, Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - VISIBLE_BUFFER)));
  const endIdx = $derived(
    Math.min(
      sortedRows.length,
      Math.ceil((scrollTop + containerHeight) / ROW_HEIGHT) + VISIBLE_BUFFER
    )
  );
  const visibleRows = $derived(sortedRows.slice(startIdx, endIdx));
  const offsetY = $derived(startIdx * ROW_HEIGHT);
  const gridMinWidth = $derived(50 + fields.length * 120);

  $effect(() => {
    const currentRows = rows;
    untrack(() => {
      if (currentRows !== lastRowsRef) {
        lastRowsRef = currentRows;
        sortField = null;
        selectedRows = new Set();
        contextMenu = null;
        columnContextMenu = null;
        scrollTop = 0;
        if (containerEl) containerEl.scrollTop = 0;
        if (headerEl) headerEl.scrollLeft = 0;
      }
    });
  });

  function handleScroll(e: Event) {
    const target = e.target as HTMLElement;
    scrollTop = target.scrollTop;
    if (headerEl && headerEl.scrollLeft !== target.scrollLeft) {
      headerEl.scrollLeft = target.scrollLeft;
    }
  }

  function handleHeaderClick(idx: number) {
    if (sortField === idx) {
      sortDir = sortDir === 'asc' ? 'desc' : 'asc';
    } else {
      sortField = idx;
      sortDir = 'asc';
    }
  }

  function handleRowClick(idx: number, e: Pick<MouseEvent, 'shiftKey'>) {
    if (e.shiftKey) {
      // range select
      const last = [...selectedRows].at(-1) ?? idx;
      const [lo, hi] = [Math.min(last, idx), Math.max(last, idx)];
      const newSel = new Set(selectedRows);
      for (let i = lo; i <= hi; i++) newSel.add(i);
      selectedRows = newSel;
    } else {
      const newSel = new Set<number>();
      newSel.add(idx);
      selectedRows = newSel;
    }
  }

  function handleContextMenu(e: MouseEvent, rowIdx: number, colIdx?: number) {
    e.preventDefault();
    contextMenu = { x: e.clientX, y: e.clientY, rowIdx, colIdx };
  }

  function copyCell(rowIdx: number, colIdx: number) {
    const val = sortedRows[rowIdx]?.[colIdx];
    navigator.clipboard.writeText(formatValue(val));
    contextMenu = null;
  }

  function copyRowCsv(rowIdx: number) {
    const row = sortedRows[rowIdx];
    const csv = row.map(v => {
      const s = formatValue(v);
      return s.includes(',') || s.includes('"') || s.includes('\n')
        ? `"${s.replace(/"/g, '""')}"`
        : s;
    }).join(',');
    navigator.clipboard.writeText(csv);
    contextMenu = null;
  }

  function copyRowJson(rowIdx: number) {
    const row = sortedRows[rowIdx];
    const obj: Record<string, any> = {};
    fields.forEach((f, i) => obj[f.name] = row[i]);
    navigator.clipboard.writeText(JSON.stringify(obj, null, 2));
    contextMenu = null;
  }

  function formatValue(value: JsonValue | undefined): string {
    return value === null || value === undefined ? '' : formatCellValue(value);
  }

  function getContextMenuItems(): ContextMenuItem[] {
    if (!contextMenu) return [];
    const { rowIdx, colIdx } = contextMenu;
    const row = sortedRows[rowIdx];
    if (!row) return [];
    const items: ContextMenuItem[] = [];

    if (colIdx !== undefined) {
      const field = fields[colIdx];
      const val = row[colIdx];

      items.push({
        label: 'Inspect Cell',
        icon: '⛶',
        shortcut: 'Space',
        action: () => {
          inspectCell = { rowIdx, colIdx };
        },
      });
      items.push({ separator: true });
      items.push({
        label: 'Copy Cell Value',
        icon: '📋',
        shortcut: 'Ctrl+C',
        action: () => {
          void navigator.clipboard?.writeText(val === null || val === undefined ? '' : String(val));
        },
      });
      if (field) {
        items.push({
          label: 'Copy Column Name',
          icon: '📋',
          action: () => {
            void navigator.clipboard?.writeText(field.name);
          },
        });
      }
      items.push({
        label: 'Copy for IN statement',
        icon: '📋',
        action: () => {
          void navigator.clipboard?.writeText(formatAsInStatement([val]));
        },
      });
      items.push({ separator: true });
    }

    const colNames = fields.map((f) => f.name);
    const rowObj: Record<string, any> = {};
    fields.forEach((f, i) => {
      rowObj[f.name] = row[i];
    });

    items.push({
      label: 'Copy as SQL INSERT',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(formatAsSqlInsert('result', colNames, row));
      },
    });
    items.push({
      label: 'Copy as Markdown',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(formatAsMarkdownTable(colNames, [row]));
      },
    });
    items.push({
      label: 'Copy as TSV for Excel',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(formatAsTsv([row], colNames));
      },
    });
    items.push({
      label: 'Copy Row as CSV',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(formatAsCsv([row], colNames));
      },
    });
    items.push({
      label: 'Copy Row as JSON',
      icon: '📋',
      action: () => {
        void navigator.clipboard?.writeText(JSON.stringify(rowObj, null, 2));
      },
    });

    return items;
  }

  function handleHeaderContextMenu(e: MouseEvent, colIdx: number) {
    e.preventDefault();
    e.stopPropagation();
    columnContextMenu = { x: e.clientX, y: e.clientY, colIdx };
  }

  function getColumnContextMenuItems(): ContextMenuItem[] {
    if (!columnContextMenu) return [];
    const { colIdx } = columnContextMenu;
    const field = fields[colIdx];
    if (!field) return [];
    const colVals = rows.map((r) => r[colIdx]);

    return [
      {
        label: 'Sort Ascending',
        icon: '↑',
        action: () => {
          sortField = colIdx;
          sortDir = 'asc';
        },
      },
      {
        label: 'Sort Descending',
        icon: '↓',
        action: () => {
          sortField = colIdx;
          sortDir = 'desc';
        },
      },
      { separator: true },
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
          void navigator.clipboard?.writeText(formatAsInStatement(colVals));
        },
      },
    ];
  }

  function isNull(v: any): boolean {
    return v === null || v === undefined;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svelte:window onclick={() => (contextMenu = null)} onkeydown={(e) => { if (e.key === 'Escape') contextMenu = null; }} />
<div class="results-grid">
  {#if loading}
    <div class="results-grid__loading">Running query…</div>
  {:else if error}
    <div class="results-grid__error">
      <span class="results-grid__error-icon">✕</span>
      <pre>{error}</pre>
    </div>
  {:else if fields.length === 0}
    <div class="results-grid__empty">No results</div>
  {:else}
    <!-- Status bar -->
    <div class="results-grid__statusbar">
      <span>
        {#if displayCap > 0 && rows.length > displayCap}
          Showing {displayCap.toLocaleString()} of {rowCount.toLocaleString()} rows
        {:else}
          {rowCount.toLocaleString()} rows
        {/if}
      </span>
      {#if executionTimeMs !== undefined}
        <span>{executionTimeMs}ms</span>
      {/if}

      <div class="results-grid__cap-selector">
        <label for="results-cap-select">Limit:</label>
        <select id="results-cap-select" bind:value={displayCap} class="cap-select">
          <option value={500}>500</option>
          <option value={1000}>1,000</option>
          <option value={5000}>5,000</option>
          <option value={10000}>10,000</option>
          <option value={0}>All ({rows.length.toLocaleString()})</option>
        </select>
      </div>

      {#if displayCap > 0 && rows.length > displayCap}
        <button class="results-grid__load-more-btn" onclick={() => { displayCap += 1000; }}>
          ＋ Load 1,000 more
        </button>
      {/if}

      <button class="results-grid__export-btn" onclick={onExport}>Export</button>
    </div>

    <!-- Grid -->
    <div
      class="grid-wrapper"
      style="--grid-min-width: {gridMinWidth}px; --grid-cols: 50px repeat({fields.length}, minmax(120px, 1fr));"
    >
      <!-- Header (sticky) -->
      <div class="grid-header" bind:this={headerEl}>
        <div class="grid-header-inner">
          <div class="grid-col grid-col--row-num">#</div>
          {#each fields as field, i}
            <div
              class="grid-col grid-col--header"
              onclick={() => handleHeaderClick(i)}
              oncontextmenu={(e) => handleHeaderContextMenu(e, i)}
              onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); handleHeaderClick(i); } }}
              tabindex="0"
              role="columnheader"
              aria-sort={sortField === i ? (sortDir === 'asc' ? 'ascending' : 'descending') : 'none'}
            >
              {field.name}
              {#if sortField === i}
                <span class="sort-icon">{sortDir === 'asc' ? '↑' : '↓'}</span>
              {/if}
            </div>
          {/each}
        </div>
      </div>

      <!-- Virtual scroll container -->
      <div
        class="grid-body"
        bind:this={containerEl}
        bind:clientHeight={containerHeight}
        onscroll={handleScroll}
        role="grid"
      >
        <div class="grid-canvas" style="height: {totalHeight}px;">
          <div class="grid-content" style="transform: translateY({offsetY}px);">
            {#each visibleRows as row, vi (startIdx + vi)}
              {@const absIdx = startIdx + vi}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div
                class="grid-row"
                class:grid-row--selected={selectedRows.has(absIdx)}
                class:grid-row--even={absIdx % 2 === 0}
                onclick={(e) => handleRowClick(absIdx, e)}
                oncontextmenu={(e) => handleContextMenu(e, absIdx)}
                role="row"
                tabindex="0"
                onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); handleRowClick(absIdx, e); } }}
                aria-selected={selectedRows.has(absIdx)}
              >
                <div class="grid-cell grid-cell--row-num">{absIdx + 1}</div>
                {#each row as cell, ci}
                  <!-- svelte-ignore a11y_click_events_have_key_events -->
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class="grid-cell"
                    class:grid-cell--null={isNull(cell)}
                    role="gridcell"
                    tabindex="0"
                    title={formatValue(cell)}
                    ondblclick={(e) => { e.stopPropagation(); inspectCell = { rowIdx: absIdx, colIdx: ci }; }}
                    oncontextmenu={(e) => { e.stopPropagation(); handleContextMenu(e, absIdx, ci); }}
                  >
                    {#if isNull(cell)}
                      <span class="null-badge">NULL</span>
                    {:else}
                      {formatValue(cell)}
                    {/if}
                  </div>
                {/each}
              </div>
            {/each}
          </div>
        </div>
      </div>
    </div>
  {/if}

  <!-- Context menu -->
  {#if contextMenu}
    <ContextMenu
      items={getContextMenuItems()}
      x={contextMenu.x}
      y={contextMenu.y}
      onClose={() => { contextMenu = null; }}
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

  <!-- Slide-over Cell Inspector -->
  {#if inspectCell && sortedRows[inspectCell.rowIdx]}
    {@const targetField = fields[inspectCell.colIdx]}
    {@const cellVal = sortedRows[inspectCell.rowIdx][inspectCell.colIdx]}
    <CellInspector
      fieldName={targetField?.name ?? 'Cell'}
      dataType={targetField?.data_type}
      rowNumber={inspectCell.rowIdx + 1}
      value={cellVal}
      editable={false}
      onClose={() => { inspectCell = null; }}
    />
  {/if}
</div>

<style>
  .results-grid {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-primary);
    position: relative;
    overflow: hidden;
  }

  .results-grid__loading,
  .results-grid__empty {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    color: var(--text-muted);
    font-size: 0.875rem;
  }

  .results-grid__error {
    padding: 1rem;
    color: #f87171;
    font-size: 0.875rem;
  }
  .results-grid__error pre { margin: 0.5rem 0 0; white-space: pre-wrap; word-break: break-word; }

  .results-grid__statusbar {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.375rem 0.75rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    font-size: 0.75rem;
    color: var(--text-muted);
    flex-shrink: 0;
  }



  .results-grid__cap-selector {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-left: 1rem;
    font-size: 0.75rem;
    color: var(--text-muted);
  }

  .cap-select {
    background: var(--bg-secondary);
    border: 1px solid var(--border);
    border-radius: 3px;
    color: var(--text-primary);
    font-size: 0.75rem;
    padding: 1px 4px;
  }

  .results-grid__load-more-btn {
    background: rgba(99, 102, 241, 0.15);
    border: 1px solid rgba(99, 102, 241, 0.3);
    color: var(--accent);
    padding: 0.125rem 0.5rem;
    border-radius: 3px;
    cursor: pointer;
    font-size: 0.75rem;
    font-weight: 500;
  }

  .results-grid__load-more-btn:hover {
    background: rgba(99, 102, 241, 0.25);
  }

  .results-grid__export-btn {
    margin-left: auto;
    background: none;
    border: 1px solid var(--border);
    color: var(--text-muted);
    padding: 0.125rem 0.5rem;
    border-radius: 3px;
    cursor: pointer;
    font-size: 0.75rem;
  }
  .results-grid__export-btn:hover { background: var(--bg-hover); color: var(--text-primary); }

  .grid-wrapper {
    flex: 1;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    position: relative;
  }

  .grid-header {
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
    overflow: hidden;
    width: 100%;
  }

  .grid-header-inner,
  .grid-row {
    display: grid;
    grid-template-columns: var(--grid-cols);
    min-width: max(100%, var(--grid-min-width));
    width: max(100%, var(--grid-min-width));
    box-sizing: border-box;
  }

  .grid-body {
    flex: 1;
    overflow: auto;
    overflow-anchor: none;
    position: relative;
  }

  .grid-canvas {
    position: relative;
    min-width: max(100%, var(--grid-min-width));
    width: max(100%, var(--grid-min-width));
  }

  .grid-content {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    width: 100%;
    will-change: transform;
  }

  .grid-col, .grid-cell {
    padding: 0 0.625rem;
    font-size: 0.8125rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    box-sizing: border-box;
    display: flex;
    align-items: center;
  }

  .grid-col--row-num,
  .grid-cell--row-num {
    color: var(--text-muted);
    justify-content: flex-end;
  }

  .grid-col--header {
    cursor: pointer;
    user-select: none;
    display: flex;
    align-items: center;
    gap: 0.25rem;
    height: 32px;
    font-weight: 500;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }
  .grid-col--header:hover { background: var(--bg-hover); }

  .sort-icon { color: var(--accent); }

  .grid-row {
    height: 32px;
    border-bottom: 1px solid var(--border-subtle);
    cursor: default;
  }
  .grid-row--even { background: var(--bg-row-even); }
  .grid-row:hover { background: var(--bg-hover); }
  .grid-row--selected { background: var(--bg-selected) !important; }

  .grid-cell { line-height: 32px; }
  .grid-cell--null { color: var(--text-muted); }
  .null-badge {
    font-size: 0.6875rem;
    background: rgba(255,255,255,0.1);
    border-radius: 3px;
    padding: 0 0.25rem;
    color: var(--text-muted);
  }
</style>
