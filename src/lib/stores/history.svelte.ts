import { invoke } from '@tauri-apps/api/core';

export interface HistoryEntry {
  id: string | null;
  connection_id: string | null;
  sql: string;
  execution_time_ms: number | null;
  executed_at: number;
  had_error: boolean;
  error_msg: string | null;
}
export const historyState = $state({ revision: 0 });

export async function recordHistory(connectionId: string | undefined, sql: string, elapsed: number, error?: string) {
  const entry: HistoryEntry = {
    id: null, connection_id: connectionId ?? null, sql, execution_time_ms: elapsed,
    executed_at: Math.floor(Date.now() / 1000), had_error: error !== undefined, error_msg: error ?? null,
  };
  await invoke('add_history_entry', { entry });
  historyState.revision++;
}
