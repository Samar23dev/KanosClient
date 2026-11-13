<script lang="ts">
  import BaseModal from '../Modal/BaseModal.svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
  }

  let { open, onClose }: Props = $props();

  let search = $state('');

  interface ShortcutItem {
    keys: string[];
    description: string;
    category: 'General' | 'Navigation' | 'Editor' | 'Data Grid';
  }

  const shortcuts: ShortcutItem[] = [
    // General
    { category: 'General', keys: ['Ctrl', 'Shift', 'N'], description: 'Open new concurrent KanosClient window' },
    { category: 'General', keys: ['Ctrl', 'K'], description: 'Open Command Palette' },
    { category: 'General', keys: ['Ctrl', 'Shift', 'P'], description: 'Open Command Palette (VS Code style)' },
    { category: 'General', keys: ['Ctrl', 'B'], description: 'Toggle Sidebar visibility' },
    { category: 'General', keys: ['F5'], description: 'Refresh Database Schema' },
    { category: 'General', keys: ['Ctrl', 'R'], description: 'Refresh Database Schema' },
    { category: 'General', keys: ['Ctrl', '='], description: 'Zoom In' },
    { category: 'General', keys: ['Ctrl', '-'], description: 'Zoom Out' },
    { category: 'General', keys: ['Ctrl', '0'], description: 'Reset Zoom (100%)' },
    { category: 'General', keys: ['F11'], description: 'Toggle Full Screen' },
    { category: 'General', keys: ['Ctrl', 'Shift', 'Q'], description: 'Disconnect active session' },
    { category: 'General', keys: ['Ctrl', '/'], description: 'Open Keyboard Shortcuts Reference' },
    { category: 'General', keys: ['Esc'], description: 'Close modal, drawer, palette, or context menu' },

    // Navigation & Tabs
    { category: 'Navigation', keys: ['Ctrl', 'N'], description: 'Open new SQL query tab' },
    { category: 'Navigation', keys: ['Ctrl', 'T'], description: 'Open new SQL query tab' },
    { category: 'Navigation', keys: ['Ctrl', 'W'], description: 'Close current active tab' },
    { category: 'Navigation', keys: ['Ctrl', 'Tab'], description: 'Switch to next tab' },
    { category: 'Navigation', keys: ['Ctrl', 'Shift', 'Tab'], description: 'Switch to previous tab' },
    { category: 'Navigation', keys: ['Ctrl', '1…8'], description: 'Switch directly to tab 1–8' },
    { category: 'Navigation', keys: ['Ctrl', '9'], description: 'Switch to last tab' },
    { category: 'Navigation', keys: ['Right Click'], description: 'Tab context menu (close others, duplicate)' },
    { category: 'Navigation', keys: ['Arrow Left / Right'], description: 'Adjust sidebar width splitter' },

    // Query Editor
    { category: 'Editor', keys: ['Ctrl', 'Enter'], description: 'Execute current query or selection' },
    { category: 'Editor', keys: ['Cmd', 'Enter'], description: 'Execute current query (macOS)' },
    { category: 'Editor', keys: ['Ctrl', 'Space'], description: 'Trigger SQL autocomplete' },
    { category: 'Editor', keys: ['Ctrl', 'Shift', 'F'], description: 'Format SQL query' },

    // Data Grid & Table View
    { category: 'Data Grid', keys: ['Right Click'], description: 'Cell context menu (copy, filter, NULL, inspect)' },
    { category: 'Data Grid', keys: ['Double Click'], description: 'Edit selected cell value' },
    { category: 'Data Grid', keys: ['Enter'], description: 'Commit cell edit value' },
  ];

  const categories = ['General', 'Navigation', 'Editor', 'Data Grid'] as const;

  const filteredShortcuts = $derived(
    shortcuts.filter(
      s =>
        s.description.toLowerCase().includes(search.trim().toLowerCase()) ||
        s.keys.some(k => k.toLowerCase().includes(search.trim().toLowerCase())) ||
        s.category.toLowerCase().includes(search.trim().toLowerCase())
    )
  );
</script>

<BaseModal title="Keyboard Shortcuts" {open} {onClose}>
  <div class="shortcuts-container">
    <div class="shortcuts-search-wrap">
      <input
        type="text"
        placeholder="Filter shortcuts…"
        bind:value={search}
        class="shortcuts-search"
        aria-label="Filter shortcuts"
      />
    </div>

    <div class="shortcuts-list">
      {#each categories as cat}
        {@const group = filteredShortcuts.filter(s => s.category === cat)}
        {#if group.length > 0}
          <div class="category-group">
            <h4 class="category-title">{cat}</h4>
            <div class="category-items">
              {#each group as item}
                <div class="shortcut-row">
                  <span class="shortcut-desc">{item.description}</span>
                  <div class="shortcut-keys">
                    {#each item.keys as k}
                      <kbd class="key-cap">{k}</kbd>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          </div>
        {/if}
      {/each}
      {#if filteredShortcuts.length === 0}
        <div class="shortcuts-empty">No shortcuts matching "{search}"</div>
      {/if}
    </div>
  </div>
</BaseModal>

<style>
  .shortcuts-container {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    max-height: 60vh;
  }

  .shortcuts-search-wrap {
    display: flex;
  }

  .shortcuts-search {
    width: 100%;
    background: var(--bg-primary, #181825);
    border: 1px solid var(--border, #313244);
    border-radius: 6px;
    padding: 6px 10px;
    color: var(--text-primary, #cdd6f4);
    font-size: 0.85rem;
    outline: none;
  }

  .shortcuts-search:focus {
    border-color: var(--accent, #6366f1);
  }

  .shortcuts-list {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding-right: 4px;
  }

  .category-group {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .category-title {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--accent, #6366f1);
  }

  .category-items {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .shortcut-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 6px;
    border-radius: 4px;
    font-size: 0.8125rem;
  }

  .shortcut-row:hover {
    background: var(--bg-hover, #313244);
  }

  .shortcut-desc {
    color: var(--text-primary, #cdd6f4);
  }

  .shortcut-keys {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .key-cap {
    display: inline-block;
    padding: 2px 6px;
    font-size: 0.72rem;
    font-family: inherit;
    background: var(--bg-primary, #181825);
    border: 1px solid var(--border, #313244);
    border-radius: 4px;
    color: var(--text-primary, #cdd6f4);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.2);
  }

  .shortcuts-empty {
    text-align: center;
    font-size: 0.8rem;
    color: var(--text-muted, #9399b2);
    padding: 1.5rem 0;
  }
</style>
