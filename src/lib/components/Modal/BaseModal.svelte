<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    title: string;
    open: boolean;
    onClose: () => void;
    children?: import('svelte').Snippet;
  }

  let { title, open, onClose, children }: Props = $props();
  let dialogEl = $state<HTMLDivElement | null>(null);

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && open) {
      e.stopPropagation();
      onClose();
    }
  }

  function handleBackdrop(e: MouseEvent) {
    if (e.target === e.currentTarget) {
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={handleBackdrop} role="presentation">
    <div
      bind:this={dialogEl}
      class="modal-box"
      role="dialog"
      aria-modal="true"
      aria-labelledby="modal-title"
      tabindex="-1"
    >
      <div class="modal-header">
        <h3 id="modal-title" class="modal-title">{title}</h3>
        <button class="modal-close" onclick={onClose} aria-label="Close modal">✕</button>
      </div>
      <div class="modal-body">
        {@render children?.()}
      </div>
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 10000;
    background: rgba(0, 0, 0, 0.55);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 1rem;
  }

  .modal-box {
    background: var(--bg-secondary, #1e1e2e);
    border: 1px solid var(--border, #313244);
    border-radius: 8px;
    box-shadow: 0 20px 40px rgba(0, 0, 0, 0.6);
    width: min(440px, 95vw);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    color: var(--text-primary, #cdd6f4);
  }

  .modal-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border, #313244);
  }

  .modal-title {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 600;
  }

  .modal-close {
    background: transparent;
    border: none;
    color: var(--text-muted, #9399b2);
    font-size: 0.85rem;
    cursor: pointer;
    padding: 2px 6px;
    border-radius: 4px;
  }

  .modal-close:hover {
    background: var(--bg-hover, #313244);
    color: var(--text-primary, #cdd6f4);
  }

  .modal-body {
    padding: 1rem;
  }
</style>
