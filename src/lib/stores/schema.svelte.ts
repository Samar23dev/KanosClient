import { invoke } from '@tauri-apps/api/core';

export interface TableOrView {
  schema?: string;
  name: string;
  entity_type: 'table' | 'view' | 'materialized_view' | 'routine';
  row_count?: number;
  engine?: string;
}

export interface TableColumn {
  column_name: string;
  data_type: string;
  nullable: boolean;
  generated: boolean;
  has_default: boolean;
  default_value?: string;
  ordinal_position: number;
  schema_name?: string;
  table_name?: string;
}

export interface TableIndex {
  name: string;
  table: string;
  schema?: string;
  columns: { name: string; ordinal_position: number }[];
  unique: boolean;
  primary: boolean;
}

export interface Routine {
  name: string;
  schema?: string;
  routine_type: 'function' | 'procedure' | 'aggregate';
  return_type?: string;
}

// ---------------------------------------------------------------------------
// Svelte 5 reactive state
// ---------------------------------------------------------------------------

export const schemaState = $state({
  tables: [] as TableOrView[],
  views: [] as TableOrView[],
  routines: [] as Routine[],
  databases: [] as string[],
  columnsByTable: {} as Record<string, TableColumn[]>,
  isLoading: false,
  error: null as string | null,
  schemaFilter: '',
  showTables: true,
  showViews: true,
  showRoutines: true,
});
let loadGeneration = 0;

// ---------------------------------------------------------------------------
// Derived: filtered entities
// ---------------------------------------------------------------------------

export function filteredEntities(): TableOrView[] {
  const filter = schemaState.schemaFilter.toLowerCase();
  const items: TableOrView[] = [
    ...(schemaState.showTables ? schemaState.tables : []),
    ...(schemaState.showViews ? schemaState.views : []),
    ...(schemaState.showRoutines ? schemaState.routines.map(r => ({ ...r, entity_type: 'routine' as const })) : []),
  ];

  if (!filter) return items;

  // Prefix match first, then contains — mirrors Beekeeper's TableList
  const prefixMatches = items.filter(i => i.name.toLowerCase().startsWith(filter));
  const containsMatches = items.filter(
    i => !i.name.toLowerCase().startsWith(filter) && i.name.toLowerCase().includes(filter)
  );
  return [...prefixMatches, ...containsMatches];
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

export async function loadSchema(sid: string, schema?: string) {
  const generation = ++loadGeneration;
  schemaState.isLoading = true;
  schemaState.error = null;
  try {
    const [t, v, r, dbs] = await Promise.all([
      invoke<TableOrView[]>('list_tables', { sessionId: sid, database: null, schema: schema ?? null }),
      invoke<TableOrView[]>('list_views', { sessionId: sid, schema: schema ?? null }),
      invoke<Routine[]>('list_routines', { sessionId: sid, schema: schema ?? null }),
      invoke<string[]>('list_databases', { sessionId: sid }),
    ]);
    if (generation !== loadGeneration) return;
    schemaState.tables = t;
    schemaState.views = v;
    schemaState.routines = r;
    schemaState.databases = dbs;
  } catch (e) {
    if (generation === loadGeneration) schemaState.error = String(e);
  } finally {
    if (generation === loadGeneration) schemaState.isLoading = false;
  }
}

export async function refreshSchema(sid: string) {
  return loadSchema(sid);
}

export function clearSchema() {
  loadGeneration++;
  schemaState.tables = [];
  schemaState.views = [];
  schemaState.routines = [];
  schemaState.databases = [];
  schemaState.columnsByTable = {};
  schemaState.error = null;
  schemaState.isLoading = false;
}

export async function loadColumns(
  sid: string,
  table: string,
  schema?: string
): Promise<TableColumn[]> {
  return invoke<TableColumn[]>('list_columns', {
    sessionId: sid,
    table,
    schema: schema ?? null,
  });
}

export async function loadIndexes(
  sid: string,
  table: string,
  schema?: string
): Promise<TableIndex[]> {
  return invoke<TableIndex[]>('list_indexes', {
    sessionId: sid,
    table,
    schema: schema ?? null,
  });
}
