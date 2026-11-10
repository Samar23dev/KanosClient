export interface PersistedTab {
  id: string;
  connection_id: string | null;
  tab_type: string;
  title: string;
  content: string | null;
  position: number;
  is_active: boolean;
  created_at: number;
  updated_at: number;
}

// OpenTab has only one content field; version table metadata without changing the backend contract.
export function encodeTableContent(tableName: string, schemaName?: string): string {
  return JSON.stringify({ version: 1, tableName, schemaName });
}

export function decodeTableContent(content: string | null, legacyTitle: string): { tableName: string; schemaName?: string } {
  try {
    const value = JSON.parse(content ?? 'null');
    if (value?.version === 1 && typeof value.tableName === 'string' &&
        (value.schemaName === undefined || typeof value.schemaName === 'string')) {
      return { tableName: value.tableName, schemaName: value.schemaName };
    }
  } catch { /* Legacy table tabs stored only their title. */ }
  return { tableName: legacyTitle };
}
