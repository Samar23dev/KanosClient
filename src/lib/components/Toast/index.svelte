<script lang="ts">
  import { onDestroy } from 'svelte';

  interface Toast {
    id: string;
    type: 'success' | 'error' | 'warning' | 'info';
    message: string;
    duration?: number;
  }

  let toasts = $state<Toast[]>([]);
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  onDestroy(() => { for (const timer of timers.values()) clearTimeout(timer); });

  export function show(type: Toast['type'], message: string, duration = 4000) {
    const id = crypto.randomUUID();
    toasts = [...toasts, { id, type, message, duration }];
    if (duration > 0) {
      timers.set(id, setTimeout(() => dismiss(id), duration));
    }
  }

  export function dismiss(id: string) {
    clearTimeout(timers.get(id));
    timers.delete(id);
    toasts = toasts.filter(t => t.id !== id);
  }

  const icons: Record<Toast['type'], string> = {
    success: '✓',
    error: '✕',
    warning: '⚠',
    info: 'ℹ',
  };
</script>

<div class="toast-container" role="alert" aria-live="polite">
  {#each toasts as toast (toast.id)}
    <div class="toast toast--{toast.type}" role="status">
      <span class="toast__icon">{icons[toast.type]}</span>
      <span class="toast__message">{toast.message}</span>
      <button class="toast__close" onclick={() => dismiss(toast.id)} aria-label="Close">✕</button>
    </div>
  {/each}
</div>

<style>
  .toast-container {
    position: fixed;
    bottom: 1.5rem;
    right: 1.5rem;
    z-index: 9999;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    max-width: 380px;
  }

  .toast {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    padding: 0.75rem 1rem;
    border-radius: 6px;
    font-size: 0.875rem;
    color: #fff;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.3);
    animation: slideIn 0.2s ease;
  }

  @keyframes slideIn {
    from { transform: translateX(100%); opacity: 0; }
    to   { transform: translateX(0);   opacity: 1; }
  }

  .toast--success  { background: #1a7f4b; }
  .toast--error    { background: #b91c1c; }
  .toast--warning  { background: #b45309; }
  .toast--info     { background: #1d4ed8; }

  .toast__icon  { font-weight: bold; flex-shrink: 0; }
  .toast__message { flex: 1; word-break: break-word; }

  .toast__close {
    background: none;
    border: none;
    color: rgba(255,255,255,0.75);
    cursor: pointer;
    font-size: 0.875rem;
    padding: 0;
    flex-shrink: 0;
    line-height: 1;
  }
  .toast__close:hover { color: #fff; }
</style>
