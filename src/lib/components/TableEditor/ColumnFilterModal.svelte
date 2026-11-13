<script lang="ts">
  import { untrack } from 'svelte';

  interface ColumnItem {
    name: string;
    data_type?: string | null;
    visible: boolean;
  }

  interface Props {
    columns: ColumnItem[];
    onApply: (visibleColumnNames: string[]) => void;
    onClose: () => void;
  }

  let { columns, onApply, onClose }: Props = $props();

  // Local draft of visibility initialized without reactive prop warning
  let draft = $state<Record<string, boolean>>(
    untrack(() => Object.fromEntries(columns.map(c => [c.name, c.visible])))
  );

  let searchQuery = $state('');

  const searchedColumns = $derived(
    columns.filter(c =>
      c.name.toLowerCase().includes(searchQuery.trim().toLowerCase()) ||
      (c.data_type && c.data_type.toLowerCase().includes(searchQuery.trim().toLowerCase()))
    )
  );

  const selectedCount = $derived(
    Object.values(draft).filter(Boolean).length
  );

  const allSelected = $derived(
    columns.length > 0 && selectedCount === columns.length
  );

  const noneSelected = $derived(
    selectedCount === 0
  );

  function toggleAll() {
    const nextState = !allSelected;
    const nextDraft: Record<string, boolean> = {};
    for (const c of columns) {
      nextDraft[c.name] = nextState;
    }
    draft = nextDraft;
  }

  function toggleColumn(name: string) {
    draft = { ...draft, [name]: !draft[name] };
  }

  function handleApply() {
    if (noneSelected) return;
    const visibleNames = columns
      .filter(c => draft[c.name])
      .map(c => c.name);
    onApply(visibleNames);
    onClose();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    }
    if (e.key === 'Enter' && !noneSelected) {
      e.preventDefault();
      handleApply();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="modal-backdrop" onclick={onClose}>
  <div class="modal-dialog" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" aria-labelledby="col-filter-title" tabindex="-1">
    <div class="modal-header">
      <div class="modal-title" id="col-filter-title">
        <span>Columns to Display</span>
        <span class="count-badge">{selectedCount} of {columns.length} selected</span>
      </div>
      <button class="btn-close" onclick={onClose} aria-label="Close">✕</button>
    </div>

    <div class="modal-search">
      <input
        type="text"
        class="search-input"
        placeholder="Filter columns…"
        bind:value={searchQuery}
        aria-label="Filter columns"
      />
      {#if searchQuery}
        <button class="btn-clear" onclick={() => { searchQuery = ''; }} aria-label="Clear search">✕</button>
      {/if}
    </div>

    <div class="modal-list-header">
      <label class="col-item col-item--all">
        <input
          type="checkbox"
          checked={allSelected}
          onchange={toggleAll}
        />
        <span class="col-name font-bold">Select All</span>
      </label>
    </div>

    <div class="modal-list" role="group" aria-label="Columns">
      {#each searchedColumns as col (col.name)}
        <label class="col-item">
          <input
            type="checkbox"
            checked={!!draft[col.name]}
            onchange={() => toggleColumn(col.name)}
          />
          <span class="col-name">{col.name}</span>
          {#if col.data_type}
            <span class="col-type">{col.data_type}</span>
          {/if}
        </label>
      {/each}

      {#if searchedColumns.length === 0}
        <div class="empty-notice">No columns matching "{searchQuery}"</div>
      {/if}
    </div>

    <div class="modal-footer">
      <div class="footer-notice">
        {#if noneSelected}
          <span class="warning-text">At least 1 column must be visible</span>
        {/if}
      </div>
      <div class="footer-actions">
        <button class="btn btn--secondary" type="button" onclick={onClose}>Cancel</button>
        <button class="btn btn--primary" type="button" onclick={handleApply} disabled={noneSelected}>Apply</button>
      </div>
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 1000;
    background: rgba(0, 0, 0, 0.45);
    display: flex;
    align-items: center;
    justify-content: center;
    backdrop-filter: blur(2px);
  }

  .modal-dialog {
    width: 380px;
    max-width: 90vw;
    max-height: 85vh;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.35);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    animation: modalPop 0.15s ease-out;
  }

  @keyframes modalPop {
    from { opacity: 0; transform: scale(0.96); }
    to { opacity: 1; transform: scale(1); }
  }

  .modal-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    background: var(--bg-secondary);
  }

  .modal-title {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.875rem;
    font-weight: 600;
    color: var(--text-primary);
  }

  .count-badge {
    font-size: 0.6875rem;
    padding: 0.125rem 0.375rem;
    background: rgba(99, 102, 241, 0.12);
    color: var(--accent);
    border-radius: 10px;
    font-weight: normal;
  }

  .btn-close {
    background: transparent;
    border: none;
    color: var(--text-muted);
    font-size: 0.875rem;
    cursor: pointer;
    padding: 0.25rem;
    border-radius: 4px;
  }
  .btn-close:hover { color: #f87171; }

  .modal-search {
    position: relative;
    padding: 0.5rem 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
  }

  .search-input {
    width: 100%;
    box-sizing: border-box;
    padding: 0.375rem 0.625rem;
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--text-primary);
    font-size: 0.8125rem;
    outline: none;
  }
  .search-input:focus {
    border-color: var(--accent);
  }

  .btn-clear {
    position: absolute;
    right: 1.25rem;
    top: 50%;
    transform: translateY(-50%);
    background: transparent;
    border: none;
    color: var(--text-muted);
    font-size: 0.75rem;
    cursor: pointer;
  }

  .modal-list-header {
    padding: 0.375rem 0.75rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border-subtle);
  }

  .modal-list {
    flex: 1;
    overflow-y: auto;
    padding: 0.25rem 0;
    max-height: 320px;
  }

  .col-item {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    padding: 0.375rem 0.75rem;
    cursor: pointer;
    font-size: 0.8125rem;
    color: var(--text-primary);
    user-select: none;
    transition: background 0.1s;
  }
  .col-item:hover {
    background: var(--bg-hover);
  }

  .col-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .font-bold { font-weight: 600; }

  .col-type {
    font-size: 0.6875rem;
    color: var(--text-muted);
    font-family: var(--font-mono);
    text-transform: uppercase;
  }

  .empty-notice {
    padding: 1.5rem;
    text-align: center;
    color: var(--text-muted);
    font-size: 0.75rem;
  }

  .modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.625rem 0.75rem;
    border-top: 1px solid var(--border);
    background: var(--bg-secondary);
  }

  .footer-notice {
    font-size: 0.6875rem;
  }

  .warning-text {
    color: #f87171;
  }

  .footer-actions {
    display: flex;
    gap: 0.375rem;
    margin-left: auto;
  }

  .btn {
    padding: 0.25rem 0.75rem;
    border-radius: 4px;
    font-size: 0.8125rem;
    cursor: pointer;
  }

  .btn--secondary {
    background: transparent;
    border: 1px solid var(--border);
    color: var(--text-muted);
  }
  .btn--secondary:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .btn--primary {
    background: var(--accent);
    border: 1px solid var(--accent);
    color: #fff;
    font-weight: 500;
  }
  .btn--primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
</style>
