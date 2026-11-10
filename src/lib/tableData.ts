export type JsonValue = null | boolean | number | string | JsonValue[] | { [key: string]: JsonValue };
export interface QueryField { name: string; data_type: string | null; generated?: boolean; }
interface ColumnMetadata { column_name: string; data_type: string; generated?: boolean; }

export function normalizeQueryFields(fields: QueryField[], columns: ColumnMetadata[]): QueryField[] {
  return fields.map(field => {
    const column = columns.find(c => c.column_name === field.name);
    return { ...field, data_type: column?.data_type ?? field.data_type,
      generated: column?.generated ?? field.generated ?? false };
  });
}

// Reserve every top-level tag, including malformed/unknown ones, just as the native binder does.
export function isTaggedValue(value: JsonValue | undefined): value is { [key: string]: JsonValue } {
  return value !== null && typeof value === 'object' && !Array.isArray(value) && Object.hasOwn(value, '$kanos_type');
}

export function formatCellValue(value: JsonValue | undefined): string {
  if (value === undefined) return 'DEFAULT';
  if (value === null) return 'NULL';
  if (isTaggedValue(value)) {
    if (value.$kanos_type === 'blob' && typeof value.hex === 'string' && /^(?:[a-f0-9]{2})*$/i.test(value.hex)) {
      const bytes = value.hex.length / 2;
      return `BLOB x'${value.hex}' (${bytes} ${bytes === 1 ? 'byte' : 'bytes'})`;
    }
    if (value.$kanos_type === 'integer' && typeof value.value === 'string' && /^-?\d+$/.test(value.value)) {
      return `INTEGER ${value.value} (exact)`;
    }
    return `Tagged value (read-only): ${JSON.stringify(value)}`;
  }
  return typeof value === 'object' ? JSON.stringify(value) : String(value);
}

export function cellWriteRestriction(field: QueryField, value?: JsonValue): string | null {
  if (field.generated) return 'Generated columns are read-only';
  if (/blob|binary|bytea/i.test(field.data_type ?? '')) return 'Binary columns are read-only; use SQL for exact typed values';
  if (isTaggedValue(value)) return 'Tagged cells are read-only; use SQL for exact typed values';
  if (typeof value === 'number' && (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value)))) {
    return 'Unsafe numeric values cannot be written; use SQL for exact typed values';
  }
  return null;
}
export interface QueryResult {
  fields: QueryField[];
  rows: JsonValue[][];
  row_count: number;
  affected_rows: number | null;
  execution_time_ms: number;
}
export type CellMode = 'text' | 'number' | 'boolean' | 'json' | 'null' | 'default';

export function parseCellValue(text: string, mode: CellMode, dataType = '', connectionType = 'generic'): JsonValue | undefined {
  if (mode === 'default') return undefined;
  if (mode === 'null') return null;
  if (mode === 'text') return text;
  if (mode === 'boolean') {
    if (text === 'true' || text === '1') return true;
    if (text === 'false' || text === '0') return false;
    throw new Error('Boolean values must be true, false, 1, or 0');
  }
  if (mode === 'json') {
    const value = JSON.parse(text) as JsonValue;
    if (isTaggedValue(value)) throw new Error('Tagged cells cannot be written; use SQL for exact typed values');
    return value;
  }
  if (!text.trim() || !/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(text.trim())) {
    throw new Error('Enter a valid number (empty text is not NULL)');
  }
  const value = Number(text);
  if (!Number.isFinite(value)) throw new Error('Number must be finite');
  if (connectionType !== 'sqlite' && /int/i.test(dataType) && !Number.isInteger(value)) throw new Error('This column requires an integer');
  if (Number.isInteger(value) && !Number.isSafeInteger(value)) throw new Error('Integer exceeds JavaScript safe precision; use SQL instead');
  return value;
}

export function cellMode(value: JsonValue | undefined, dataType = '', connectionType = 'generic'): CellMode {
  if (value === undefined) return 'default';
  if (value === null) return 'null';
  if (typeof value === 'boolean') return 'boolean';
  if (typeof value === 'number') return 'number';
  if (typeof value === 'object') return 'json';
  if (connectionType !== 'sqlite' && /bool/i.test(dataType)) return 'boolean';
  // Actual SQLite storage classes can differ from the declared column affinity.
  return 'text';
}

export function pageWindow<T>(rows: T[], pageSize: number) {
  return { rows: rows.slice(0, pageSize), hasMore: rows.length > pageSize };
}

export function primaryKeySelectors(fields: QueryField[], row: JsonValue[], primaryKeys: string[], connectionType = 'generic') {
  if (!primaryKeys.length) throw new Error('A primary key is required for row changes');
  return primaryKeys.map(column => {
    const index = fields.findIndex(f => f.name === column);
    const value = row[index];
    const isMongoObjectId = connectionType === 'mongodb' && column === '_id' &&
      value !== null && typeof value === 'object' && !Array.isArray(value) &&
      Object.keys(value).length === 1 && typeof value.$oid === 'string' && /^[a-f\d]{24}$/i.test(value.$oid);
    const isMongoInt64 = connectionType === 'mongodb' && column === '_id' &&
      value !== null && typeof value === 'object' && !Array.isArray(value) &&
      Object.keys(value).length === 1 && typeof value.$numberLong === 'string' && /^-?\d+$/.test(value.$numberLong);
    if (index < 0 || value === undefined || value === null || (typeof value === 'object' && !isMongoObjectId && !isMongoInt64) || /blob|binary|bytea/i.test(fields[index]?.data_type ?? '') ||
        (typeof value === 'number' && (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value))))) {
      throw new Error('This row has a missing, NULL, tagged, binary, or unsafe primary key; use SQL instead');
    }
    return { column, value };
  });
}

export function buildTableChanges(table: string, schema: string | undefined, fields: QueryField[],
  rows: JsonValue[][], primaryKeys: string[], edits: Record<string, JsonValue>, deleted: number[],
  inserted: Record<string, JsonValue>[], connectionType = 'generic') {
  const target = { table, schema: schema ?? null };
  const updates = Object.entries(edits).filter(([key]) => !deleted.includes(Number(key.split(',')[0]))).map(([key, value]) => {
    const [rowIndex, columnIndex] = key.split(',').map(Number);
    const field = fields[columnIndex];
    const originalRow = rows[rowIndex];
    if (!field || !originalRow || columnIndex < 0 || columnIndex >= originalRow.length) throw new Error('Invalid cell selected for update');
    const restriction = cellWriteRestriction(field, originalRow[columnIndex]) ?? cellWriteRestriction(field, value);
    if (restriction) throw new Error(restriction);
    if (primaryKeys.includes(field.name)) throw new Error('Primary key editing is not supported');
    return { ...target, column: field.name, primary_keys: primaryKeySelectors(fields, rows[rowIndex], primaryKeys, connectionType),
      value, column_type: field.data_type };
  });
  const deletes = deleted.map(index => ({ ...target, primary_keys: primaryKeySelectors(fields, rows[index], primaryKeys, connectionType) }));
  const inserts = inserted.map(row => {
    if (!Object.keys(row).length) throw new Error('Set at least one value in each new row; default-only inserts are not supported');
    for (const [column, value] of Object.entries(row)) {
      const field = fields.find(f => f.name === column);
      if (!field) throw new Error(`Unknown insert column: ${column}`);
      const restriction = cellWriteRestriction(field, value);
      if (restriction) throw new Error(restriction);
    }
    return { ...target, data: [row] };
  });
  return { inserts, updates, deletes };
}
