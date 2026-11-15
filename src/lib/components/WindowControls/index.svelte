<script lang="ts">
  import { onMount } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';

  let isMaximized = $state(false);
  const isMac = typeof navigator !== 'undefined' && navigator.userAgent.includes('Mac');
  const showControls = isTauri() && !isMac;

  onMount(() => {
    if (!showControls) return;

    let unlisten: (() => void) | undefined;
    const win = getCurrentWindow();

    win.isMaximized().then((m) => {
      isMaximized = m;
    }).catch(() => {});

    win.onResized(async () => {
      try {
        isMaximized = await win.isMaximized();
      } catch {
        // Ignored if window closing
      }
    }).then((stop) => {
      unlisten = stop;
    }).catch(() => {});

    return () => {
      try {
        const res = unlisten?.();
        if (res && typeof (res as Promise<unknown>).catch === 'function') {
          (res as Promise<unknown>).catch(() => {});
        }
      } catch {
        // Ignored
      }
    };
  });

  async function handleMinimize() {
    try {
      await getCurrentWindow().minimize();
    } catch (e) {
      console.warn('Failed to minimize window:', e);
    }
  }

  async function handleToggleMaximize() {
    try {
      const win = getCurrentWindow();
      await win.toggleMaximize();
      isMaximized = await win.isMaximized();
    } catch (e) {
      console.warn('Failed to toggle maximize window:', e);
    }
  }

  async function handleClose() {
    try {
      await getCurrentWindow().close();
    } catch (e) {
      console.warn('Failed to close window:', e);
    }
  }
</script>

{#if showControls}
  <div class="window-controls" role="group" aria-label="Window controls">
    <button
      type="button"
      class="win-btn win-btn--minimize"
      onclick={handleMinimize}
      title="Minimize"
      aria-label="Minimize"
    >
      <svg width="11" height="11" viewBox="0 0 11 11" fill="none">
        <path d="M1 5.5h9" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" />
      </svg>
    </button>
    <button
      type="button"
      class="win-btn win-btn--maximize"
      onclick={handleToggleMaximize}
      title={isMaximized ? 'Restore' : 'Maximize'}
      aria-label={isMaximized ? 'Restore' : 'Maximize'}
    >
      {#if isMaximized}
        <svg width="11" height="11" viewBox="0 0 11 11" fill="none">
          <path d="M3.5 1.5h6v6h-6z" stroke="currentColor" stroke-width="1.1" />
          <path d="M1.5 3.5h6v6h-6z" stroke="currentColor" stroke-width="1.1" fill="var(--bg-secondary)" />
        </svg>
      {:else}
        <svg width="11" height="11" viewBox="0 0 11 11" fill="none">
          <rect x="1.5" y="1.5" width="8" height="8" rx="1" stroke="currentColor" stroke-width="1.1" />
        </svg>
      {/if}
    </button>
    <button
      type="button"
      class="win-btn win-btn--close"
      onclick={handleClose}
      title="Close"
      aria-label="Close"
    >
      <svg width="11" height="11" viewBox="0 0 11 11" fill="none">
        <path d="M1.5 1.5l8 8M9.5 1.5l-8 8" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" />
      </svg>
    </button>
  </div>
{/if}

<style>
  .window-controls {
    display: inline-flex;
    align-items: center;
    height: 38px;
    margin-left: 6px;
    margin-right: -0.875rem; /* Extends flush to the window edge */
    flex-shrink: 0;
    pointer-events: auto;
    -webkit-app-region: no-drag;
  }

  .win-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 38px;
    background: transparent;
    border: none;
    padding: 0;
    color: var(--text-muted);
    cursor: pointer;
    transition: background 0.08s, color 0.08s;
  }

  .win-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .win-btn--close:hover {
    background: #e81123 !important;
    color: #ffffff !important;
  }

  .win-btn:active {
    opacity: 0.85;
  }
</style>
