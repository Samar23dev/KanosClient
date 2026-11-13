<script lang="ts">
  import type { JsonValue } from '$lib/tableData';

  interface Props {
    fieldName: string;
    dataType?: string | null;
    rowNumber?: number;
    value: JsonValue | undefined;
    editable?: boolean;
    onSave?: (newValue: JsonValue) => void;
    onClose: () => void;
  }

  let {
    fieldName,
    dataType = null,
    rowNumber,
    value,
    editable = false,
    onSave,
    onClose,
  }: Props = $props();

  // Determine initial representation
  function getInitialText(): string {
    if (value === undefined) return '';
    if (value === null) return 'null';
    if (typeof value === 'object') {
      try {
        return JSON.stringify(value, null, 2);
      } catch {
        return String(value);
      }
    }
    return String(value);
  }

  let editText = $state(getInitialText());
  let activeTab = $state<'formatted' | 'raw' | 'info'>('formatted');
  let copied = $state(false);
  let saveError = $state<string | null>(null);

  // Detect types
  const isJsonObject = $derived(
    value !== null && typeof value === 'object' && !Array.isArray(value) && !(value as any)?.$kanos_type
  );
  const isJsonArray = $derived(Array.isArray(value));
  const isJson = $derived(isJsonObject || isJsonArray);
  const isTagged = $derived(
    value !== null && typeof value === 'object' && !Array.isArray(value) && Object.hasOwn(value as object, '$kanos_type')
  );

  // Timestamp detection
  const timestampInfo = $derived.by(() => {
    if (typeof value === 'number') {
      // Milliseconds or seconds epoch?
      let date: Date | null = null;
      if (value > 1000000000000 && value < 20000000000000) {
        date = new Date(value);
      } else if (value > 1000000000 && value < 20000000000) {
        date = new Date(value * 1000);
      }
      if (date && !isNaN(date.getTime())) {
        return {
          iso: date.toISOString(),
          utc: date.toUTCString(),
          local: date.toLocaleString(),
        };
      }
    } else if (typeof value === 'string' && /^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}/.test(value)) {
      const date = new Date(value);
      if (!isNaN(date.getTime())) {
        return {
          iso: date.toISOString(),
          utc: date.toUTCString(),
          local: date.toLocaleString(),
        };
      }
    }
    return null;
  });

  const byteLength = $derived.by(() => {
    if (typeof value === 'string') return new TextEncoder().encode(value).length;
    if (isTagged && (value as any).$kanos_type === 'blob' && typeof (value as any).hex === 'string') {
      return (value as any).hex.length / 2;
    }
    return null;
  });

  function copyText(text: string) {
    navigator.clipboard.writeText(text);
    copied = true;
    setTimeout(() => { copied = false; }, 2000);
  }

  function formatCurrentJson() {
    try {
      const parsed = JSON.parse(editText);
      editText = JSON.stringify(parsed, null, 2);
      saveError = null;
    } catch (e) {
      saveError = `Cannot format: invalid JSON (${String(e)})`;
    }
  }

  function handleSave() {
    if (!editable || !onSave) return;
    saveError = null;

    try {
      let finalVal: JsonValue;
      if (isJson || (activeTab === 'formatted' && (editText.trim().startsWith('{') || editText.trim().startsWith('[')))) {
        finalVal = JSON.parse(editText);
      } else if (editText === 'null') {
        finalVal = null;
      } else if (typeof value === 'number') {
        const num = Number(editText);
        if (isNaN(num)) throw new Error('Value must be a valid number');
        finalVal = num;
      } else if (typeof value === 'boolean') {
        if (editText !== 'true' && editText !== 'false') throw new Error('Value must be true or false');
        finalVal = editText === 'true';
      } else {
        finalVal = editText;
      }
      onSave(finalVal);
      onClose();
    } catch (e) {
      saveError = String(e);
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    }
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter' && editable) {
      e.preventDefault();
      handleSave();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<!-- Backdrop -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="inspector-backdrop" onclick={onClose}>
  <!-- Slide-over Drawer -->
  <div class="inspector-drawer" onclick={(e) => e.stopPropagation()}>
    <!-- Header -->
    <div class="inspector-header">
      <div class="inspector-title">
        <span class="inspector-field-name">{fieldName}</span>
        {#if dataType}
          <span class="inspector-badge">{dataType}</span>
        {/if}
        {#if rowNumber !== undefined}
          <span class="inspector-row-label">Row #{rowNumber}</span>
        {/if}
      </div>

      <div class="inspector-header-actions">
        <button
          class="btn-icon"
          onclick={() => copyText(editText)}
          title="Copy content"
          aria-label="Copy content"
        >
          {copied ? '✓ Copied' : '📋 Copy'}
        </button>
        <button
          class="btn-icon btn-icon--close"
          onclick={onClose}
          title="Close (Esc)"
          aria-label="Close"
        >
          ✕
        </button>
      </div>
    </div>

    <!-- Navigation Tabs -->
    <div class="inspector-tabs">
      <button
        class="inspector-tab"
        class:inspector-tab--active={activeTab === 'formatted'}
        onclick={() => { activeTab = 'formatted'; }}
      >
        Editor
      </button>
      <button
        class="inspector-tab"
        class:inspector-tab--active={activeTab === 'raw'}
        onclick={() => { activeTab = 'raw'; }}
      >
        Raw Text
      </button>
      {#if timestampInfo || byteLength !== null || isTagged}
        <button
          class="inspector-tab"
          class:inspector-tab--active={activeTab === 'info'}
          onclick={() => { activeTab = 'info'; }}
        >
          Details
        </button>
      {/if}

      {#if activeTab === 'formatted' && (isJson || editText.trim().startsWith('{') || editText.trim().startsWith('['))}
        <button
          class="inspector-action-btn"
          onclick={formatCurrentJson}
          title="Prettify JSON"
        >
          Format JSON
        </button>
      {/if}
    </div>

    <!-- Body -->
    <div class="inspector-body">
      {#if saveError}
        <div class="inspector-error">{saveError}</div>
      {/if}

      {#if activeTab === 'formatted' || activeTab === 'raw'}
        <div class="editor-container">
          <textarea
            class="inspector-textarea"
            bind:value={editText}
            readonly={!editable}
            spellcheck="false"
            aria-label="Cell content"
          ></textarea>
        </div>
      {:else if activeTab === 'info'}
        <div class="info-container">
          {#if byteLength !== null}
            <div class="info-row">
              <span class="info-label">Size:</span>
              <span class="info-value">{byteLength} bytes ({Math.round(byteLength / 1024 * 10) / 10} KB)</span>
            </div>
          {/if}

          {#if isTagged}
            <div class="info-row">
              <span class="info-label">Kanos Tag:</span>
              <span class="info-value">{(value as any)?.$kanos_type}</span>
            </div>
          {/if}

          {#if timestampInfo}
            <div class="info-section-title">Timestamp Detected</div>
            <div class="info-row">
              <span class="info-label">ISO 8601:</span>
              <span class="info-value">{timestampInfo.iso}</span>
            </div>
            <div class="info-row">
              <span class="info-label">UTC:</span>
              <span class="info-value">{timestampInfo.utc}</span>
            </div>
            <div class="info-row">
              <span class="info-label">Local Time:</span>
              <span class="info-value">{timestampInfo.local}</span>
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Footer -->
    <div class="inspector-footer">
      <div class="inspector-footer-info">
        {#if editable}
          <span>Ctrl/Cmd+Enter to save · Esc to close</span>
        {:else}
          <span>Read-only view · Esc to close</span>
        {/if}
      </div>

      <div class="inspector-footer-actions">
        <button class="btn btn--secondary" onclick={onClose}>Cancel</button>
        {#if editable}
          <button class="btn btn--primary" onclick={handleSave}>Save changes</button>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .inspector-backdrop {
    position: fixed;
    inset: 0;
    z-index: 999;
    background: rgba(0, 0, 0, 0.4);
    display: flex;
    justify-content: flex-end;
  }

  .inspector-drawer {
    width: 480px;
    max-width: 90vw;
    height: 100%;
    background: var(--bg-primary);
    border-left: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    box-shadow: -4px 0 24px rgba(0, 0, 0, 0.25);
    animation: slideIn 0.18s ease-out;
  }

  @keyframes slideIn {
    from { transform: translateX(100%); }
    to { transform: translateX(0); }
  }

  .inspector-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--border);
    background: var(--bg-secondary);
  }

  .inspector-title {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    overflow: hidden;
  }

  .inspector-field-name {
    font-weight: 600;
    font-size: 0.875rem;
    color: var(--text-primary);
  }

  .inspector-badge {
    font-size: 0.6875rem;
    padding: 0.125rem 0.375rem;
    background: rgba(99, 102, 241, 0.12);
    color: var(--accent);
    border-radius: 3px;
    text-transform: uppercase;
    font-weight: 600;
  }

  .inspector-row-label {
    font-size: 0.75rem;
    color: var(--text-muted);
  }

  .inspector-header-actions {
    display: flex;
    align-items: center;
    gap: 0.375rem;
  }

  .btn-icon {
    background: transparent;
    border: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 0.75rem;
    padding: 0.25rem 0.5rem;
    border-radius: 4px;
    cursor: pointer;
    transition: all 0.1s;
  }
  .btn-icon:hover {
    color: var(--text-primary);
    background: var(--bg-hover);
  }
  .btn-icon--close:hover {
    color: #f87171;
  }

  .inspector-tabs {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.375rem 1rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
  }

  .inspector-tab {
    background: transparent;
    border: none;
    color: var(--text-muted);
    font-size: 0.75rem;
    padding: 0.25rem 0.5rem;
    border-radius: 3px;
    cursor: pointer;
  }
  .inspector-tab:hover {
    color: var(--text-primary);
  }
  .inspector-tab--active {
    background: var(--bg-input);
    color: var(--text-primary);
    font-weight: 500;
  }

  .inspector-action-btn {
    margin-left: auto;
    background: none;
    border: 1px solid var(--border);
    color: var(--accent);
    font-size: 0.6875rem;
    padding: 0.125rem 0.375rem;
    border-radius: 3px;
    cursor: pointer;
  }
  .inspector-action-btn:hover {
    background: var(--bg-hover);
  }

  .inspector-body {
    flex: 1;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    padding: 0.75rem 1rem;
  }

  .inspector-error {
    background: rgba(248, 113, 113, 0.1);
    color: #f87171;
    padding: 0.5rem;
    border-radius: 4px;
    font-size: 0.75rem;
    margin-bottom: 0.5rem;
  }

  .editor-container {
    flex: 1;
    display: flex;
    flex-direction: column;
  }

  .inspector-textarea {
    flex: 1;
    width: 100%;
    box-sizing: border-box;
    background: var(--bg-input);
    color: var(--text-primary);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.625rem;
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    line-height: 1.5;
    resize: none;
    outline: none;
  }
  .inspector-textarea:focus {
    border-color: var(--accent);
  }

  .info-container {
    padding: 0.5rem 0;
    font-size: 0.8125rem;
  }

  .info-row {
    display: flex;
    gap: 0.5rem;
    padding: 0.375rem 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .info-label {
    width: 100px;
    color: var(--text-muted);
    font-weight: 500;
  }

  .info-value {
    color: var(--text-primary);
    font-family: var(--font-mono);
    word-break: break-all;
  }

  .info-section-title {
    margin-top: 1rem;
    margin-bottom: 0.25rem;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--accent);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .inspector-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.75rem 1rem;
    background: var(--bg-secondary);
    border-top: 1px solid var(--border);
  }

  .inspector-footer-info {
    font-size: 0.6875rem;
    color: var(--text-muted);
  }

  .inspector-footer-actions {
    display: flex;
    gap: 0.5rem;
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
  .btn--primary:hover {
    background: var(--accent-hover);
  }
</style>
