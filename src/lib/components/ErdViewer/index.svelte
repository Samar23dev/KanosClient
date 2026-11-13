<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { schemaState, type TableColumn } from '$lib/stores/schema.svelte.ts';
  import { onMount } from 'svelte';

  interface Props {
    sessionId: string;
    onOpenTable: (tableName: string, schema?: string) => void;
  }

  let { sessionId, onOpenTable }: Props = $props();

  interface ErdRelation {
    from_table: string;
    from_column: string;
    to_table: string;
    to_column: string;
    schema?: string;
  }

  interface TableNode {
    id: string;
    name: string;
    schema?: string;
    columns: TableColumn[];
    x: number;
    y: number;
    width: number;
    height: number;
  }

  let loading = $state(true);
  let error = $state<string | null>(null);
  let relations = $state<ErdRelation[]>([]);
  let tableColumns = $state<Record<string, TableColumn[]>>({});
  let nodes = $state<TableNode[]>([]);

  // Canvas pan / zoom state
  let panX = $state(40);
  let panY = $state(40);
  let zoom = $state(1);
  let isPanning = $state(false);
  let panStart = { x: 0, y: 0 };

  // Dragging individual node
  let draggingNodeId = $state<string | null>(null);
  let dragOffset = { x: 0, y: 0 };

  // Highlighted relation
  let selectedTable = $state<string | null>(null);

  onMount(async () => {
    await loadErdData();
  });

  async function loadErdData() {
    loading = true;
    error = null;
    try {
      const allRelations: ErdRelation[] = [];
      const colMap: Record<string, TableColumn[]> = {};

      // Load columns and relations for each table
      const tables = schemaState.tables;
      for (const t of tables) {
        try {
          const cols = await invoke<TableColumn[]>('list_columns', {
            sessionId,
            table: t.name,
            schema: t.schema ?? null,
          });
          colMap[t.name] = cols;
        } catch {
          colMap[t.name] = [];
        }

        try {
          const rels = await invoke<ErdRelation[]>('list_relations', {
            sessionId,
            table: t.name,
            schema: t.schema ?? null,
          });
          allRelations.push(...rels);
        } catch {
          // Rel lookup might fail or not be supported on engine
        }
      }

      relations = allRelations;
      tableColumns = colMap;

      // Arrange nodes in a smart grid layout
      const colsPerRow = Math.max(1, Math.ceil(Math.sqrt(tables.length * 1.5)));
      const nodeWidth = 220;
      const nodeSpacingX = 80;
      const nodeSpacingY = 70;

      nodes = tables.map((t, i) => {
        const row = Math.floor(i / colsPerRow);
        const col = i % colsPerRow;
        const cols = colMap[t.name] || [];
        const headerHeight = 36;
        const rowHeight = 22;
        const height = headerHeight + Math.min(cols.length, 10) * rowHeight + 10;

        return {
          id: t.name,
          name: t.name,
          schema: t.schema,
          columns: cols,
          x: col * (nodeWidth + nodeSpacingX) + 50,
          y: row * (260 + nodeSpacingY) + 50,
          width: nodeWidth,
          height,
        };
      });
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  function handleWheel(e: WheelEvent) {
    e.preventDefault();
    const zoomFactor = e.deltaY < 0 ? 1.1 : 0.9;
    const newZoom = Math.min(Math.max(0.3, zoom * zoomFactor), 2.5);
    zoom = newZoom;
  }

  function startPan(e: MouseEvent) {
    if ((e.target as HTMLElement).closest('.erd-node')) return;
    isPanning = true;
    panStart = { x: e.clientX - panX, y: e.clientY - panY };
  }

  function onMouseMove(e: MouseEvent) {
    if (isPanning) {
      panX = e.clientX - panStart.x;
      panY = e.clientY - panStart.y;
    } else if (draggingNodeId) {
      const node = nodes.find(n => n.id === draggingNodeId);
      if (node) {
        node.x = (e.clientX - panX) / zoom - dragOffset.x;
        node.y = (e.clientY - panY) / zoom - dragOffset.y;
      }
    }
  }

  function endPanOrDrag() {
    isPanning = false;
    draggingNodeId = null;
  }

  function startDragNode(e: MouseEvent, nodeId: string) {
    e.stopPropagation();
    const node = nodes.find(n => n.id === nodeId);
    if (!node) return;
    draggingNodeId = nodeId;
    const mouseCanvasX = (e.clientX - panX) / zoom;
    const mouseCanvasY = (e.clientY - panY) / zoom;
    dragOffset = { x: mouseCanvasX - node.x, y: mouseCanvasY - node.y };
  }

  function resetView() {
    panX = 40;
    panY = 40;
    zoom = 1;
  }

  function getBezierPath(fromNode: TableNode, toNode: TableNode): string {
    const fromCenter = { x: fromNode.x + fromNode.width / 2, y: fromNode.y + fromNode.height / 2 };
    const toCenter = { x: toNode.x + toNode.width / 2, y: toNode.y + toNode.height / 2 };

    let startX = fromNode.x + fromNode.width;
    let startY = fromCenter.y;
    let endX = toNode.x;
    let endY = toCenter.y;

    if (fromCenter.x > toCenter.x) {
      startX = fromNode.x;
      endX = toNode.x + toNode.width;
    }

    const dx = Math.abs(endX - startX) * 0.5;
    return `M ${startX} ${startY} C ${startX + (startX < endX ? dx : -dx)} ${startY}, ${endX - (startX < endX ? dx : -dx)} ${endY}, ${endX} ${endY}`;
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="erd-container"
  role="region"
  aria-label="Entity Relationship Diagram"
  onwheel={handleWheel}
  onmousedown={startPan}
  onmousemove={onMouseMove}
  onmouseup={endPanOrDrag}
>
  <!-- Toolbar -->
  <div class="erd-toolbar">
    <button class="erd-btn" onclick={resetView} title="Reset view">⌂ Reset</button>
    <button class="erd-btn" onclick={() => { zoom = Math.min(2.5, zoom * 1.2); }} title="Zoom in">＋</button>
    <button class="erd-btn" onclick={() => { zoom = Math.max(0.3, zoom * 0.8); }} title="Zoom out">－</button>
    <span class="erd-zoom-label">{Math.round(zoom * 100)}%</span>
    <span class="erd-stat">{nodes.length} tables · {relations.length} relations</span>
  </div>

  {#if loading}
    <div class="erd-status">Loading ERD relationships…</div>
  {:else if error}
    <div class="erd-status erd-status--error">Failed to load ERD: {error}</div>
  {:else if nodes.length === 0}
    <div class="erd-status">No tables found to visualize.</div>
  {:else}
    <!-- Canvas viewport -->
    <div
      class="erd-canvas"
      style="transform: translate({panX}px, {panY}px) scale({zoom}); transform-origin: 0 0;"
    >
      <!-- SVG Lines for Foreign Keys -->
      <svg class="erd-svg-layer" aria-hidden="true">
        <defs>
          <marker id="arrow" viewBox="0 0 10 10" refX="6" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
            <path d="M 0 1 L 8 5 L 0 9 z" fill="#6366f1" />
          </marker>
        </defs>
        {#each relations as rel}
          {@const fromNode = nodes.find(n => n.name === rel.from_table)}
          {@const toNode = nodes.find(n => n.name === rel.to_table)}
          {#if fromNode && toNode}
            {@const isHighlighted = selectedTable === rel.from_table || selectedTable === rel.to_table}
            <path
              d={getBezierPath(fromNode, toNode)}
              class="erd-edge"
              class:erd-edge--active={isHighlighted}
              marker-end="url(#arrow)"
            />
          {/if}
        {/each}
      </svg>

      <!-- Table Nodes -->
      {#each nodes as node (node.id)}
        {@const isSelected = selectedTable === node.name}
        <div
          class="erd-node"
          class:erd-node--selected={isSelected}
          style="left: {node.x}px; top: {node.y}px; width: {node.width}px;"
          role="group"
          aria-label="Table {node.name}"
        >
          <!-- Table Header -->
          <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
          <div
            class="erd-node__header"
            role="button"
            tabindex="0"
            onkeydown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                selectedTable = selectedTable === node.name ? null : node.name;
              }
            }}
            onmousedown={(e) => startDragNode(e, node.id)}
            onclick={() => { selectedTable = selectedTable === node.name ? null : node.name; }}
          >
            <span class="erd-node__icon">⊞</span>
            <span class="erd-node__title" title={node.name}>{node.name}</span>
            <button
              class="erd-node__open-btn"
              title="Open table in tab"
              onclick={(e) => { e.stopPropagation(); onOpenTable(node.name, node.schema); }}
            >↗</button>
          </div>

          <!-- Table Columns list -->
          <div class="erd-node__columns">
            {#each node.columns.slice(0, 10) as col}
              <div class="erd-col-row">
                <span class="erd-col-name">{col.column_name}</span>
                <span class="erd-col-type">{col.data_type}</span>
              </div>
            {/each}
            {#if node.columns.length > 10}
              <div class="erd-col-more">+{node.columns.length - 10} more columns</div>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .erd-container {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background-color: var(--bg-primary, #181825);
    user-select: none;
    cursor: grab;
  }

  .erd-container:active {
    cursor: grabbing;
  }

  .erd-toolbar {
    position: absolute;
    top: 12px;
    left: 12px;
    z-index: 100;
    display: flex;
    align-items: center;
    gap: 6px;
    background: var(--bg-secondary, #1e1e2e);
    border: 1px solid var(--border, #313244);
    border-radius: 6px;
    padding: 4px 8px;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.3);
  }

  .erd-btn {
    background: transparent;
    border: 1px solid var(--border, #313244);
    border-radius: 4px;
    color: var(--text-primary, #cdd6f4);
    padding: 2px 8px;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .erd-btn:hover {
    background: var(--bg-hover, #313244);
  }

  .erd-zoom-label, .erd-stat {
    font-size: 0.75rem;
    color: var(--text-muted, #9399b2);
    margin-left: 4px;
  }

  .erd-status {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    font-size: 1rem;
    color: var(--text-muted, #9399b2);
  }

  .erd-status--error {
    color: #ef4444;
  }

  .erd-canvas {
    position: absolute;
    top: 0;
    left: 0;
    width: 5000px;
    height: 5000px;
  }

  .erd-svg-layer {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  .erd-edge {
    fill: none;
    stroke: rgba(99, 102, 241, 0.4);
    stroke-width: 1.5;
    stroke-dasharray: 4 2;
  }

  .erd-edge--active {
    stroke: #6366f1;
    stroke-width: 2.5;
    stroke-dasharray: none;
  }

  /* Node styling */
  .erd-node {
    position: absolute;
    background: var(--bg-secondary, #1e1e2e);
    border: 1px solid var(--border, #313244);
    border-radius: 6px;
    box-shadow: 0 8px 16px rgba(0, 0, 0, 0.35);
    overflow: hidden;
    cursor: default;
    transition: box-shadow 0.1s;
  }

  .erd-node--selected {
    border-color: #6366f1;
    box-shadow: 0 0 0 2px rgba(99, 102, 241, 0.4);
  }

  .erd-node__header {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    background: rgba(255, 255, 255, 0.03);
    border-bottom: 1px solid var(--border, #313244);
    cursor: move;
  }

  .erd-node__icon {
    font-size: 0.85rem;
    color: var(--accent, #6366f1);
  }

  .erd-node__title {
    font-weight: 600;
    font-size: 0.85rem;
    color: var(--text-primary, #cdd6f4);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex: 1;
  }

  .erd-node__open-btn {
    background: transparent;
    border: none;
    color: var(--text-muted, #9399b2);
    cursor: pointer;
    font-size: 0.85rem;
    padding: 0 2px;
  }

  .erd-node__open-btn:hover {
    color: var(--text-primary, #cdd6f4);
  }

  .erd-node__columns {
    padding: 6px 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .erd-col-row {
    display: flex;
    justify-content: space-between;
    font-size: 0.75rem;
  }

  .erd-col-name {
    color: var(--text-primary, #cdd6f4);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 120px;
  }

  .erd-col-type {
    color: var(--text-muted, #9399b2);
    font-family: monospace;
    font-size: 0.7rem;
  }

  .erd-col-more {
    font-size: 0.7rem;
    color: var(--text-muted, #9399b2);
    font-style: italic;
    margin-top: 2px;
  }
</style>
