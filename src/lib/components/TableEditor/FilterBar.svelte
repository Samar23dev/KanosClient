<script lang="ts">
  import type { QueryField } from '$lib/tableData';

  // Mirror the Rust FilterOperator enum values (snake_case as serialised by serde)
  export type FilterOperator =
    | 'equals' | 'not_equals'
    | 'like'   | 'not_like'
    | 'less_than' | 'less_than_or_equal'
    | 'greater_than' | 'greater_than_or_equal'
    | 'is_null' | 'is_not_null';

  export type FilterConnector = 'and' | 'or';

  export interface FilterPill {
    id: number;
    field: string;
    operator: FilterOperator;
    value: string;
    connector: FilterConnector; // connector AFTER this pill to the next
  }

  interface Props {
    fields: QueryField[];
    onApply: (pills: FilterPill[]) => void;
    onClear: () => void;
  }

  let { fields, onApply, onClear }: Props = $props();

  // Operators that need no value input
  const NO_VALUE_OPS: FilterOperator[] = ['is_null', 'is_not_null'];

  const OPERATOR_LABELS: Record<FilterOperator, string> = {
    equals: '=',
    not_equals: '≠',
    like: 'LIKE',
    not_like: 'NOT LIKE',
    less_than: '<',
    less_than_or_equal: '≤',
    greater_than: '>',
    greater_than_or_equal: '≥',
    is_null: 'IS NULL',
    is_not_null: 'IS NOT NULL',
  };

  let nextId = 0;
  let pills = $state<FilterPill[]>([]);
  let active = $derived(pills.length > 0);

  function addPill() {
    const field = fields[0]?.name ?? '';
    pills = [...pills, { id: nextId++, field, operator: 'equals', value: '', connector: 'and' }];
  }

  function removePill(id: number) {
    pills = pills.filter(p => p.id !== id);
    if (pills.length === 0) onClear();
  }

  function updatePill(id: number, patch: Partial<FilterPill>) {
    pills = pills.map(p => p.id === id ? { ...p, ...patch } : p);
  }

  function apply() {
    const valid = pills.filter(p => p.field && (NO_VALUE_OPS.includes(p.operator) || p.value.trim() !== ''));
    if (valid.length) onApply(valid);
  }

  function clear() {
    pills = [];
    onClear();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') { e.preventDefault(); apply(); }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="filter-bar" class:filter-bar--active={active} onkeydown={handleKeydown}>
  {#if pills.length === 0}
    <button class="filter-bar__add" onclick={addPill} title="Add filter">
      <span class="filter-bar__add-icon">⊕</span>
      Add filter
    </button>
  {:else}
    <div class="filter-bar__pills">
      {#each pills as pill, i (pill.id)}
        <!-- connector before pill (shown between pills) -->
        {#if i > 0}
          <button
            class="filter-bar__connector"
            onclick={() => updatePill(pill.id, { connector: pills[i - 1].connector === 'and' ? 'or' : 'and' })}
            title="Toggle AND / OR"
          >{pills[i - 1].connector.toUpperCase()}</button>
        {/if}

        <div class="filter-pill">
          <!-- Field picker -->
          <select
            class="filter-pill__field"
            value={pill.field}
            onchange={(e) => updatePill(pill.id, { field: e.currentTarget.value })}
            aria-label="Filter field"
          >
            {#each fields as f}
              <option value={f.name}>{f.name}</option>
            {/each}
          </select>

          <!-- Operator picker -->
          <select
            class="filter-pill__op"
            value={pill.operator}
            onchange={(e) => updatePill(pill.id, { operator: e.currentTarget.value as FilterOperator })}
            aria-label="Filter operator"
          >
            {#each Object.entries(OPERATOR_LABELS) as [op, label]}
              <option value={op}>{label}</option>
            {/each}
          </select>

          <!-- Value input (hidden for IS NULL / IS NOT NULL) -->
          {#if !NO_VALUE_OPS.includes(pill.operator)}
            <input
              class="filter-pill__value"
              type="text"
              placeholder="value"
              value={pill.value}
              oninput={(e) => updatePill(pill.id, { value: e.currentTarget.value })}
              aria-label="Filter value"
            />
          {/if}

          <button class="filter-pill__remove" onclick={() => removePill(pill.id)} title="Remove filter" aria-label="Remove filter">×</button>
        </div>
      {/each}

      <!-- Add another pill -->
      <button class="filter-bar__add-more" onclick={addPill} title="Add another filter" aria-label="Add filter">+</button>
    </div>

    <div class="filter-bar__actions">
      <button class="filter-bar__apply" onclick={apply}>Apply</button>
      <button class="filter-bar__clear" onclick={clear}>Clear</button>
    </div>
  {/if}
</div>

<style>
  .filter-bar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.375rem 0.75rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
    flex-wrap: wrap;
    min-height: 36px;
  }

  .filter-bar--active {
    background: color-mix(in srgb, var(--accent) 6%, var(--bg-secondary));
    border-bottom-color: color-mix(in srgb, var(--accent) 30%, var(--border));
  }

  .filter-bar__add {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    background: none;
    border: 1px dashed var(--border);
    border-radius: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
    padding: 0.25rem 0.625rem;
    cursor: pointer;
    transition: color 0.1s, border-color 0.1s;
  }
  .filter-bar__add:hover {
    color: var(--text-primary);
    border-color: var(--accent);
    border-style: solid;
  }

  .filter-bar__add-icon { font-size: 0.875rem; }

  .filter-bar__pills {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    flex-wrap: wrap;
    flex: 1;
  }

  .filter-bar__connector {
    padding: 0.125rem 0.375rem;
    background: rgba(255,255,255,0.08);
    border: 1px solid var(--border);
    border-radius: 3px;
    color: var(--accent);
    font-size: 0.6875rem;
    font-weight: 600;
    cursor: pointer;
    letter-spacing: 0.03em;
  }
  .filter-bar__connector:hover { background: rgba(255,255,255,0.14); }

  .filter-pill {
    display: flex;
    align-items: center;
    gap: 0;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 5px;
    overflow: hidden;
    height: 26px;
  }

  .filter-pill__field,
  .filter-pill__op,
  .filter-pill__value {
    background: transparent;
    border: none;
    border-right: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 0.75rem;
    padding: 0 0.375rem;
    height: 100%;
    outline: none;
  }

  .filter-pill__field { max-width: 110px; cursor: pointer; }
  .filter-pill__op    { max-width: 100px; cursor: pointer; color: var(--accent); font-weight: 500; }
  .filter-pill__value { min-width: 70px; max-width: 140px; }
  .filter-pill__value:focus { background: rgba(255,255,255,0.05); }

  .filter-pill__remove {
    padding: 0 0.375rem;
    background: none;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 0.875rem;
    height: 100%;
    display: flex;
    align-items: center;
  }
  .filter-pill__remove:hover { color: #f87171; background: rgba(248,113,113,0.1); }

  .filter-bar__add-more {
    padding: 0.125rem 0.5rem;
    background: none;
    border: 1px dashed var(--border);
    border-radius: 4px;
    color: var(--text-muted);
    font-size: 0.875rem;
    cursor: pointer;
    height: 26px;
    display: flex;
    align-items: center;
  }
  .filter-bar__add-more:hover { border-style: solid; color: var(--text-primary); }

  .filter-bar__actions {
    display: flex;
    gap: 0.375rem;
    margin-left: auto;
    flex-shrink: 0;
  }

  .filter-bar__apply,
  .filter-bar__clear {
    padding: 0.25rem 0.625rem;
    border-radius: 4px;
    font-size: 0.75rem;
    cursor: pointer;
    height: 26px;
  }

  .filter-bar__apply {
    background: var(--accent);
    border: 1px solid var(--accent);
    color: #fff;
    font-weight: 500;
  }
  .filter-bar__apply:hover { opacity: 0.85; }

  .filter-bar__clear {
    background: none;
    border: 1px solid var(--border);
    color: var(--text-muted);
  }
  .filter-bar__clear:hover { background: var(--bg-hover); color: var(--text-primary); }
</style>
