<script lang="ts">
  import {
    tabState,
    addQueryTab,
    closeTab,
    setActive,
    moveTab,
    closeOtherTabs,
    closeAllTabs,
    closeTabsToRight,
    duplicateTab,
    type Tab,
  } from '$lib/stores/tabs.svelte.ts';
  import ContextMenu, { type ContextMenuItem } from '../ContextMenu/index.svelte';

  interface Props {
    connectionId?: string;
    onNewTab?: () => void;
  }

  let { connectionId, onNewTab }: Props = $props();

  let draggedIndex = $state<number | null>(null);
  let contextMenu = $state<{ x: number; y: number; tab: Tab } | null>(null);

  const tabIcons: Record<string, string> = {
    query: '⌨',
    table: '⊞',
    history: '⏱',
    erd: '☍',
  };

  function handleClose(e: MouseEvent, id: string) {
    e.stopPropagation();
    closeTab(id);
  }

  function handleContextMenu(e: MouseEvent, tab: Tab) {
    e.preventDefault();
    e.stopPropagation();
    contextMenu = { x: e.clientX, y: e.clientY, tab };
  }

  function getContextMenuItems(tab: Tab): ContextMenuItem[] {
    const isOnly = tabState.tabs.length <= 1;
    const tabIdx = tabState.tabs.findIndex((t) => t.id === tab.id);
    const isLast = tabIdx === tabState.tabs.length - 1;

    return [
      {
        label: 'Close Tab',
        icon: '✕',
        shortcut: 'Ctrl+W',
        action: () => closeTab(tab.id),
      },
      {
        label: 'Close Other Tabs',
        icon: '⊘',
        disabled: isOnly,
        action: () => closeOtherTabs(tab.id),
      },
      {
        label: 'Close All Tabs',
        icon: '☒',
        action: () => closeAllTabs(),
      },
      {
        label: 'Close Tabs to the Right',
        icon: '⇥',
        disabled: isLast,
        action: () => closeTabsToRight(tab.id),
      },
      { separator: true },
      {
        label: 'Duplicate Tab',
        icon: '⧉',
        disabled: tab.type === 'erd',
        action: () => duplicateTab(tab.id),
      },
      {
        label: tab.type === 'table' ? 'Copy Table Name' : 'Copy Tab Title',
        icon: '📋',
        action: () => {
          void navigator.clipboard?.writeText(tab.type === 'table' && tab.tableName ? tab.tableName : tab.title);
        },
      },
    ];
  }

  function handleDragStart(e: DragEvent, index: number) {
    draggedIndex = index;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('text/plain', String(index));
    }
  }

  function handleDragOver(e: DragEvent, index: number) {
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
  }

  function handleDrop(e: DragEvent, targetIndex: number) {
    e.preventDefault();
    if (draggedIndex !== null && draggedIndex !== targetIndex) {
      moveTab(draggedIndex, targetIndex);
    }
    draggedIndex = null;
  }
</script>

<div class="tab-bar" role="tablist">
  {#each tabState.tabs as tab, i (tab.id)}
    <div
      class="tab"
      class:tab--active={tab.id === tabState.activeTabId}
      class:tab--dirty={tab.isDirty}
      class:tab--dragging={draggedIndex === i}
      draggable="true"
      ondragstart={(e) => handleDragStart(e, i)}
      ondragover={(e) => handleDragOver(e, i)}
      ondrop={(e) => handleDrop(e, i)}
      onclick={() => setActive(tab.id)}
      oncontextmenu={(e) => handleContextMenu(e, tab)}
      role="tab"
      tabindex={tab.isActive ? 0 : -1}
      onkeydown={(e) => { if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); setActive(tab.id); } }}
      aria-selected={tab.id === tabState.activeTabId}
      title={tab.title}
    >
      <span class="tab__icon">{tabIcons[tab.type] ?? '•'}</span>
      <span class="tab__title">{tab.title}</span>
      {#if tab.isDirty}
        <span class="tab__dirty" title="Unsaved changes">●</span>
      {/if}
      <button
        class="tab__close"
        onclick={(e) => handleClose(e, tab.id)}
        disabled={tab.isBusy}
        aria-label="Close {tab.title}"
      >✕</button>
    </div>
  {/each}

  <!-- Add tab button -->
  <button
    class="tab-add"
    disabled={tabState.isRestoring}
    onclick={() => {
      addQueryTab('', connectionId);
      onNewTab?.();
    }}
    title="New Query Tab (Ctrl+T)"
    aria-label="New query tab"
  >+</button>

  {#if contextMenu}
    <ContextMenu
      items={getContextMenuItems(contextMenu.tab)}
      x={contextMenu.x}
      y={contextMenu.y}
      onClose={() => { contextMenu = null; }}
    />
  {/if}
</div>

<style>
  .tab-bar {
    display: flex;
    align-items: stretch;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    flex-shrink: 0;
    min-height: 36px;
    scrollbar-width: none;
  }
  .tab-bar::-webkit-scrollbar { display: none; }

  .tab {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0 0.875rem;
    min-width: 100px;
    max-width: 180px;
    background: none;
    border: none;
    border-right: 1px solid var(--border);
    border-bottom: 2px solid transparent;
    color: var(--text-muted);
    font-size: 0.8125rem;
    cursor: pointer;
    white-space: nowrap;
    transition: color 0.1s, background 0.1s;
    position: relative;
  }
  .tab:hover { background: var(--bg-hover); color: var(--text-primary); }
  .tab--active {
    color: var(--text-primary);
    background: var(--bg-primary);
    border-bottom-color: var(--accent);
  }

  .tab--dragging {
    opacity: 0.4;
    border: 1px dashed var(--accent);
  }

  .tab__icon { font-size: 0.875rem; flex-shrink: 0; }
  .tab__title { flex: 1; overflow: hidden; text-overflow: ellipsis; }
  .tab__dirty { color: #fbbf24; font-size: 0.6rem; flex-shrink: 0; }

  .tab__close {
    background: none;
    border: none;
    color: var(--text-muted);
    font-size: 0.6875rem;
    cursor: pointer;
    padding: 0 0.125rem;
    border-radius: 3px;
    flex-shrink: 0;
    line-height: 1;
    opacity: 0;
    transition: opacity 0.1s;
  }
  .tab:hover .tab__close,
  .tab--active .tab__close { opacity: 1; }
  .tab__close:hover { background: rgba(255,255,255,0.1); color: var(--text-primary); }

  .tab-add {
    padding: 0 0.875rem;
    background: none;
    border: none;
    color: var(--text-muted);
    font-size: 1.25rem;
    cursor: pointer;
    flex-shrink: 0;
    line-height: 1;
    align-self: center;
  }
  .tab-add:hover { color: var(--text-primary); }
</style>
