<script lang="ts">
  import { onMount } from 'svelte';

  export interface ContextMenuItem {
    label?: string;
    icon?: string;
    shortcut?: string;
    action?: () => void;
    danger?: boolean;
    disabled?: boolean;
    separator?: boolean;
    header?: boolean;
  }

  interface Props {
    items: ContextMenuItem[];
    x: number;
    y: number;
    onClose: () => void;
  }

  let { items, x, y, onClose }: Props = $props();

  let menuEl = $state<HTMLDivElement | null>(null);
  let adjustedX = $state(0);
  let adjustedY = $state(0);
  let focusedIndex = $state(-1);

  $effect(() => {
    const pad = 8;
    const w = menuEl?.offsetWidth ?? 200;
    const h = menuEl?.offsetHeight ?? 200;
    const maxX = typeof window !== 'undefined' ? window.innerWidth - w - pad : 1000;
    const maxY = typeof window !== 'undefined' ? window.innerHeight - h - pad : 1000;
    adjustedX = Math.max(pad, Math.min(x, maxX));
    adjustedY = Math.max(pad, Math.min(y, maxY));
  });

  // Keyboard navigation & close listeners
  onMount(() => {

    function handleGlobalKeyDown(e: KeyboardEvent) {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        stepFocus(1);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        stepFocus(-1);
      } else if (e.key === 'Enter') {
        if (focusedIndex >= 0 && focusedIndex < items.length) {
          const item = items[focusedIndex];
          if (!item.separator && !item.disabled && item.action) {
            e.preventDefault();
            item.action();
            onClose();
          }
        }
      }
    }

    window.addEventListener('keydown', handleGlobalKeyDown, true);
    return () => {
      window.removeEventListener('keydown', handleGlobalKeyDown, true);
    };
  });

  function stepFocus(delta: number) {
    const interactiveIndices = items
      .map((item, idx) => (!item.separator && !item.header && !item.disabled ? idx : -1))
      .filter((idx) => idx !== -1);
    if (!interactiveIndices.length) return;

    const currentPos = interactiveIndices.indexOf(focusedIndex);
    const nextPos = (currentPos + delta + interactiveIndices.length) % interactiveIndices.length;
    focusedIndex = interactiveIndices[nextPos];
  }

  function handleItemClick(item: ContextMenuItem) {
    if (item.disabled || item.separator || item.header || !item.action) return;
    item.action();
    onClose();
  }
</script>

<!-- Backdrop to close on click outside -->
<div
  class="context-menu-backdrop"
  onclick={onClose}
  oncontextmenu={(e) => { e.preventDefault(); onClose(); }}
  role="presentation"
></div>

<!-- Context Menu container -->
<div
  class="context-menu"
  bind:this={menuEl}
  style="top: {adjustedY}px; left: {adjustedX}px;"
  role="menu"
  tabindex="-1"
>
  {#each items as item, idx}
    {#if item.separator}
      <div class="menu-separator" role="separator"></div>
    {:else if item.header}
      <div class="menu-header">{item.label}</div>
    {:else}
      <button
        class="menu-item"
        class:menu-item--danger={item.danger}
        class:menu-item--disabled={item.disabled}
        class:menu-item--focused={focusedIndex === idx}
        disabled={item.disabled}
        onclick={() => handleItemClick(item)}
        onmouseenter={() => { focusedIndex = idx; }}
        role="menuitem"
      >
        <span class="menu-item__icon">{item.icon ?? ''}</span>
        <span class="menu-item__label">{item.label ?? ''}</span>
        {#if item.shortcut}
          <span class="menu-item__shortcut">{item.shortcut}</span>
        {/if}
      </button>
    {/if}
  {/each}
</div>

<style>
  .context-menu-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9990;
    background: transparent;
  }

  .context-menu {
    position: fixed;
    z-index: 9995;
    min-width: 180px;
    max-width: 280px;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.22), 0 2px 6px rgba(0, 0, 0, 0.08);
    padding: 4px;
    display: flex;
    flex-direction: column;
    color: var(--text-primary);
    font-size: 0.85rem;
    animation: cm-fade 0.08s ease-out;
  }

  @keyframes cm-fade {
    from { opacity: 0; transform: scale(0.97); }
    to   { opacity: 1; transform: scale(1); }
  }

  .menu-separator {
    height: 1px;
    background: var(--border-subtle, var(--border));
    margin: 4px 6px;
  }

  .menu-header {
    font-size: 0.68rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-muted);
    padding: 6px 10px 2px;
    user-select: none;
  }

  .menu-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 10px;
    background: transparent;
    border: none;
    border-radius: 5px;
    color: var(--text-primary);
    font-size: 0.84rem;
    font-family: inherit;
    text-align: left;
    cursor: pointer;
    transition: background 0.08s;
  }

  .menu-item:hover,
  .menu-item--focused {
    background: var(--bg-selected);
  }

  .menu-item__icon {
    font-size: 0.95rem;
    width: 1.1rem;
    text-align: center;
    flex-shrink: 0;
    opacity: 0.8;
  }

  .menu-item__label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .menu-item__shortcut {
    font-size: 0.72rem;
    color: var(--text-muted);
    font-family: var(--font-mono, monospace);
    margin-left: 12px;
    flex-shrink: 0;
  }

  .menu-item--danger {
    color: #ef4444;
  }

  .menu-item--danger:hover,
  .menu-item--danger.menu-item--focused {
    background: rgba(239, 68, 68, 0.12);
    color: #ef4444;
  }

  .menu-item--disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
