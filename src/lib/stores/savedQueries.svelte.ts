import { invoke } from '@tauri-apps/api/core';

export interface SavedQuery {
  id: string;
  connection_id: string | null;
  title: string;
  sql: string;
  created_at: number;
  updated_at: number;
}

export const savedQueriesState = $state({
  queries: [] as SavedQuery[],
  isLoading: false,
  error: null as string | null,
  revision: 0,
});

export async function loadSavedQueries(connectionId?: string) {
  savedQueriesState.isLoading = true;
  savedQueriesState.error = null;
  try {
    const list = await invoke<SavedQuery[]>('list_saved_queries', {
      connectionId: connectionId ?? null,
    });
    savedQueriesState.queries = list;
  } catch (e) {
    savedQueriesState.error = String(e);
  } finally {
    savedQueriesState.isLoading = false;
  }
}

export async function saveQuery(title: string, sql: string, id?: string, connectionId?: string): Promise<string> {
  const qid = await invoke<string>('save_query', {
    id: id ?? null,
    connectionId: connectionId ?? null,
    title,
    sql,
  });
  savedQueriesState.revision++;
  void loadSavedQueries(connectionId);
  return qid;
}

export async function deleteSavedQuery(id: string, connectionId?: string) {
  await invoke('delete_saved_query', { id });
  savedQueriesState.revision++;
  void loadSavedQueries(connectionId);
}
