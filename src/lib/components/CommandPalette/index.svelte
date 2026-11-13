<script lang="ts">
  import { schemaState } from '$lib/stores/schema.svelte.ts';
  import { onMount, untrack } from 'svelte';
  import { AVAILABLE_THEMES, type ThemeId } from '$lib/themes';

  // ---------------------------------------------------------------------------
  // Props
  // ---------------------------------------------------------------------------
  interface Props {
    open: boolean;
    onClose: () => void;
    onOpenTable: (tableName: string, schema?: string) => void;
    onNewQuery: () => void;
    onOpenErd?: () => void;
    onOpenShortcuts?: () => void;
    onOpenDiff?: () => void;
    onRefreshSchema: () => void;
    onSelectTheme?: (themeId: ThemeId) => void;
    onNewWindow?: () => void;
    onToggleSidebar?: () => void;
    onToggleFullscreen?: () => void;
    onZoomIn?: () => void;
    onZoomOut?: () => void;
    onResetZoom?: () => void;
  }

  let {
    open,
    onClose,
    onOpenTable,
    onNewQuery,
    onOpenErd,
    onOpenShortcuts,
    onOpenDiff,
    onRefreshSchema,
    onSelectTheme,
    onNewWindow,
    onToggleSidebar,
    onToggleFullscreen,
    onZoomIn,
    onZoomOut,
    onResetZoom,
  }: Props = $props();

  // ---------------------------------------------------------------------------
  // State
  // ---------------------------------------------------------------------------
  let query = $state('');
  let activeIndex = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);

  // ---------------------------------------------------------------------------
  // Command palette items
  // ---------------------------------------------------------------------------
  interface PaletteItem {
    kind: 'table' | 'view' | 'action';
    label: string;
    description?: string;
    schema?: string;
    action: () => void;
    icon: string;
  }

  function buildItems(): PaletteItem[] {
    const items: PaletteItem[] = [];

    // Actions first
    if (onNewWindow) {
      items.push({
        kind: 'action',
        label: 'New Window',
        description: 'Open a new concurrent KanosClient window (Ctrl+Shift+N)',
        icon: '❐',
        action: () => { onNewWindow(); onClose(); },
      });
    }
    items.push({
      kind: 'action',
      label: 'New Query Tab',
      description: 'Open a blank SQL editor tab (Ctrl+N)',
      icon: '✦',
      action: () => { onNewQuery(); onClose(); },
    });
    if (onToggleSidebar) {
      items.push({
        kind: 'action',
        label: 'Toggle Sidebar',
        description: 'Show or hide the database sidebar (Ctrl+B)',
        icon: '▥',
        action: () => { onToggleSidebar(); onClose(); },
      });
    }
    if (onOpenErd) {
      items.push({
        kind: 'action',
        label: 'Open ERD Visualizer',
        description: 'Visual relationship diagram of database tables',
        icon: '☍',
        action: () => { onOpenErd(); onClose(); },
      });
    }
    if (onOpenShortcuts) {
      items.push({
        kind: 'action',
        label: 'Keyboard Shortcuts',
        description: 'View all keyboard shortcuts cheat sheet (Ctrl+/)',
        icon: '⌨',
        action: () => { onOpenShortcuts(); onClose(); },
      });
    }
    if (onOpenDiff) {
      items.push({
        kind: 'action',
        label: 'Schema Diff & Migration',
        description: 'Compare two tables and generate sync migration SQL',
        icon: 'Δ',
        action: () => { onOpenDiff(); onClose(); },
      });
    }
    if (onToggleFullscreen) {
      items.push({
        kind: 'action',
        label: 'Toggle Full Screen',
        description: 'Enter or exit full screen view (F11)',
        icon: '⛶',
        action: () => { onToggleFullscreen(); onClose(); },
      });
    }
    if (onZoomIn) {
      items.push({
        kind: 'action',
        label: 'Zoom In',
        description: 'Increase UI display zoom level (Ctrl+=)',
        icon: '🔍',
        action: () => { onZoomIn(); onClose(); },
      });
    }
    if (onZoomOut) {
      items.push({
        kind: 'action',
        label: 'Zoom Out',
        description: 'Decrease UI display zoom level (Ctrl+-)',
        icon: '🔍',
        action: () => { onZoomOut(); onClose(); },
      });
    }
    if (onResetZoom) {
      items.push({
        kind: 'action',
        label: 'Reset Zoom',
        description: 'Reset display zoom back to 100% (Ctrl+0)',
        icon: '🔍',
        action: () => { onResetZoom(); onClose(); },
      });
    }
    if (onSelectTheme) {
      for (const th of AVAILABLE_THEMES) {
        items.push({
          kind: 'action',
          label: `Color Theme: ${th.name}`,
          description: `Switch UI and SQL editor theme to ${th.name}`,
          icon: th.category === 'dark' ? '🌙' : '☀',
          action: () => { onSelectTheme(th.id); onClose(); },
        });
      }
    }
    items.push({
      kind: 'action',
      label: 'Refresh Schema',
      description: 'Reload tables and views from the database',
      icon: '↻',
      action: () => { onRefreshSchema(); onClose(); },
    });

    // Tables
    for (const t of schemaState.tables) {
      items.push({
        kind: 'table',
        label: t.name,
        description: t.schema ? `table · ${t.schema}` : 'table',
        schema: t.schema,
        icon: '▤',
        action: () => { onOpenTable(t.name, t.schema); onClose(); },
      });
    }

    // Views
    for (const v of schemaState.views) {
      items.push({
        kind: 'view',
        label: v.name,
        description: v.schema ? `view · ${v.schema}` : 'view',
        schema: v.schema,
        icon: '◫',
        action: () => { onOpenTable(v.name, v.schema); onClose(); },
      });
    }

    return items;
  }

  // ---------------------------------------------------------------------------
  // Fuzzy filter — simple char-sequence match with score
  // ---------------------------------------------------------------------------
  function fuzzyMatch(label: string, q: string): number {
    if (!q) return 1;
    const haystack = label.toLowerCase();
    const needle = q.toLowerCase();
    let hi = 0;
    let score = 0;
    let consecutive = 0;
    for (let ni = 0; ni < needle.length; ni++) {
      const ch = needle[ni];
      const pos = haystack.indexOf(ch, hi);
      if (pos === -1) return 0;
      consecutive = pos === hi ? consecutive + 1 : 0;
      score += 1 + consecutive * 2;
      hi = pos + 1;
    }
    // bonus for prefix match
    if (haystack.startsWith(needle)) score += 10;
    return score;
  }

  const filtered = $derived.by(() => {
    const q = query.trim();
    const all = buildItems();
    if (!q) return all;
    return all
      .map(item => ({ item, score: fuzzyMatch(item.label, q) }))
      .filter(x => x.score > 0)
      .sort((a, b) => b.score - a.score)
      .map(x => x.item);
  });

  // Reset index when results or open state changes
  $effect(() => {
    // eslint-disable-next-line @typescript-eslint/no-unused-expressions
    filtered.length; open;
    untrack(() => { activeIndex = 0; });
  });

  // Focus input when opened
  $effect(() => {
    if (open) {
      untrack(() => {
        query = '';
        activeIndex = 0;
        // Let the DOM update first
        requestAnimationFrame(() => inputEl?.focus());
      });
    }
  });

  // ---------------------------------------------------------------------------
  // Keyboard navigation
  // ---------------------------------------------------------------------------
  function handleKeydown(e: KeyboardEvent) {
    if (!open) return;
    if (e.key === 'Escape') { e.preventDefault(); onClose(); return; }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      activeIndex = Math.min(activeIndex + 1, filtered.length - 1);
      scrollActiveIntoView();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      activeIndex = Math.max(activeIndex - 1, 0);
      scrollActiveIntoView();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      filtered[activeIndex]?.action();
    }
  }

  let listEl = $state<HTMLUListElement | null>(null);
  function scrollActiveIntoView() {
    requestAnimationFrame(() => {
      const li = listEl?.querySelector('[aria-selected="true"]') as HTMLElement | null;
      li?.scrollIntoView({ block: 'nearest' });
    });
  }

  function handleBackdropClick(e: MouseEvent) {
    if ((e.target as HTMLElement).classList.contains('cp-backdrop')) onClose();
  }

  // Highlight matching chars in label
  function highlightLabel(label: string, q: string): string {
    if (!q) return escapeHtml(label);
    const lowerLabel = label.toLowerCase();
    const lowerQ = q.toLowerCase();
    let hi = 0;
    let result = '';
    for (let ni = 0; ni < lowerQ.length; ni++) {
      const ch = lowerQ[ni];
      const pos = lowerLabel.indexOf(ch, hi);
      if (pos === -1) return escapeHtml(label);
      result += escapeHtml(label.slice(hi, pos));
      result += `<mark class="cp-hl">${escapeHtml(label[pos])}</mark>`;
      hi = pos + 1;
    }
    result += escapeHtml(label.slice(hi));
    return result;
  }

  function escapeHtml(s: string): string {
    return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="cp-backdrop" onclick={handleBackdropClick} role="presentation">
    <div
      class="cp-panel"
      role="dialog"
      aria-modal="true"
      aria-label="Command palette"
      tabindex="-1"
    >
      <!-- Search input -->
      <div class="cp-search-row">
        <span class="cp-search-icon" aria-hidden="true">⌕</span>
        <input
          bind:this={inputEl}
          bind:value={query}
          onkeydown={handleKeydown}
          class="cp-input"
          type="text"
          placeholder="Search tables, views, or actions…"
          autocomplete="off"
          spellcheck="false"
          aria-label="Command search"
          aria-controls="cp-list"
          aria-activedescendant={filtered.length > 0 ? `cp-item-${activeIndex}` : undefined}
        />
        <kbd class="cp-esc-hint">esc</kbd>
      </div>

      <!-- Results list -->
      <ul
        bind:this={listEl}
        id="cp-list"
        class="cp-list"
        role="listbox"
        aria-label="Results"
      >
        {#if filtered.length === 0}
          <li class="cp-empty" role="option" aria-selected="false">No results for "{query}"</li>
        {:else}
          {#each filtered as item, i (item.kind + ':' + item.label + ':' + (item.schema ?? ''))}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <li
              id="cp-item-{i}"
              class="cp-item"
              class:cp-item--active={i === activeIndex}
              role="option"
              aria-selected={i === activeIndex}
              onclick={() => item.action()}
              onmouseenter={() => { activeIndex = i; }}
            >
              <span class="cp-item__icon" aria-hidden="true">{item.icon}</span>
              <span class="cp-item__body">
                <!-- eslint-disable-next-line svelte/no-at-html-tags -->
                <span class="cp-item__label">{@html highlightLabel(item.label, query.trim())}</span>
                {#if item.description}
                  <span class="cp-item__desc">{item.description}</span>
                {/if}
              </span>
              <span class="cp-item__badge cp-item__badge--{item.kind}">{item.kind}</span>
            </li>
          {/each}
        {/if}
      </ul>

      <!-- Footer hint -->
      <div class="cp-footer" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> navigate</span>
        <span><kbd>↵</kbd> open</span>
        <span><kbd>esc</kbd> close</span>
      </div>
    </div>
  </div>
{/if}

<style>
  /* ---- Backdrop ---- */
  .cp-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9000;
    background: rgba(0, 0, 0, 0.45);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 10vh;
  }

  /* ---- Panel ---- */
  .cp-panel {
    width: min(640px, 92vw);
    max-height: 72vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 10px;
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.25), 0 2px 8px rgba(0, 0, 0, 0.08);
    overflow: hidden;
    color: var(--text-primary);
  }

  /* ---- Search row ---- */
  .cp-search-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
  }

  .cp-search-icon {
    font-size: 1.1rem;
    opacity: 0.6;
    color: var(--text-primary);
    flex-shrink: 0;
  }

  .cp-input {
    flex: 1;
    background: transparent;
    border: none;
    outline: none;
    color: var(--text-primary);
    font-size: 1rem;
    font-family: inherit;
  }

  .cp-input::placeholder {
    color: var(--text-muted);
  }

  .cp-esc-hint {
    padding: 2px 6px;
    border-radius: 4px;
    font-size: 0.7rem;
    background: var(--bg-hover);
    color: var(--text-muted);
    border: 1px solid var(--border);
    cursor: default;
  }

  /* ---- List ---- */
  .cp-list {
    flex: 1;
    overflow-y: auto;
    list-style: none;
    margin: 0;
    padding: 0.4rem 0;
    background: var(--bg-primary);
  }

  .cp-empty {
    padding: 1.2rem 1rem;
    color: var(--text-muted);
    font-size: 0.9rem;
    text-align: center;
  }

  .cp-item {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.5rem 1rem;
    cursor: pointer;
    transition: background 0.08s;
    border-radius: 0;
    color: var(--text-primary);
  }

  .cp-item:hover,
  .cp-item--active {
    background: var(--bg-hover);
  }

  .cp-item__icon {
    font-size: 1rem;
    width: 1.4rem;
    text-align: center;
    flex-shrink: 0;
    opacity: 0.75;
    color: var(--accent);
  }

  .cp-item__body {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .cp-item__label {
    font-size: 0.92rem;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-primary);
  }

  .cp-item__desc {
    font-size: 0.75rem;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cp-item__badge {
    font-size: 0.65rem;
    padding: 2px 6px;
    border-radius: 4px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    font-weight: 600;
    flex-shrink: 0;
  }

  .cp-item__badge--table   { background: rgba(16, 185, 129, 0.14); color: #10b981; border: 1px solid rgba(16, 185, 129, 0.28); }
  .cp-item__badge--view    { background: rgba(59, 130, 246, 0.14); color: #3b82f6; border: 1px solid rgba(59, 130, 246, 0.28); }
  .cp-item__badge--action  { background: rgba(139, 92, 246, 0.14); color: #8b5cf6; border: 1px solid rgba(139, 92, 246, 0.28); }

  :global([data-theme="light"]) .cp-item__badge--table  { color: #047857; }
  :global([data-theme="light"]) .cp-item__badge--view   { color: #1d4ed8; }
  :global([data-theme="light"]) .cp-item__badge--action { color: #6d28d9; }

  /* Highlight chars */
  :global(.cp-hl) {
    background: var(--bg-selected, rgba(99, 102, 241, 0.15));
    color: var(--accent);
    font-weight: 700;
    border-radius: 2px;
    padding: 0 1px;
  }

  /* ---- Footer ---- */
  .cp-footer {
    display: flex;
    gap: 1.2rem;
    align-items: center;
    padding: 0.4rem 1rem;
    border-top: 1px solid var(--border);
    background: var(--bg-secondary);
    font-size: 0.72rem;
    color: var(--text-muted);
  }

  .cp-footer kbd {
    display: inline-block;
    padding: 1px 5px;
    border-radius: 3px;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 0.7rem;
    font-family: inherit;
    margin-right: 2px;
  }
</style>
