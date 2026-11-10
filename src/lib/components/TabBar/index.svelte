<script lang="ts">
  import { tabState, addQueryTab, closeTab, setActive } from '$lib/stores/tabs.svelte.ts';

  interface Props {
    connectionId?: string;
    onNewTab?: () => void;
  }

  let { connectionId, onNewTab }: Props = $props();

  const tabIcons: Record<string, string> = {
    query: '⌨',
    table: '⊞',
    history: '⏱',
  };

  function handleClose(e: MouseEvent, id: string) {
    e.stopPropagation();
    closeTab(id);
  }
</script>

<div class="tab-bar" role="tablist">
  {#each tabState.tabs as tab (tab.id)}
    <div
      class="tab"
      class:tab--active={tab.id === tabState.activeTabId}
      class:tab--dirty={tab.isDirty}
      onclick={() => setActive(tab.id)}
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
