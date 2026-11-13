import { invoke } from '@tauri-apps/api/core';
import { confirm } from '@tauri-apps/plugin-dialog';
import { decodeTableContent, encodeTableContent, type PersistedTab } from '../tabPersistence';

export type TabType = 'query' | 'table' | 'history' | 'erd';
export interface Tab {
  id: string;
  type: TabType;
  title: string;
  content?: string;
  tableName?: string;
  schemaName?: string;
  viewMode?: 'data' | 'structure';
  position: number;
  isActive: boolean;
  isDirty?: boolean;
  isBusy?: boolean;
  connectionId?: string;
}

export const tabState = $state({
  tabs: [] as Tab[],
  activeTabId: null as string | null,
  persistenceError: null as string | null,
  isRestoring: false,
  actionError: null as string | null,
});
let nextPosition = 0;
let generation = 0;
let persistenceQueue: Promise<void> = Promise.resolve();
const contentTimers = new Map<string, ReturnType<typeof setTimeout>>();

export function activeTab() {
  return tabState.tabs.find(t => t.id === tabState.activeTabId) ?? null;
}

function enqueue(operation: () => Promise<unknown>) {
  persistenceQueue = persistenceQueue.then(operation).then(() => {}).catch(e => {
    tabState.persistenceError = `Could not save workspace: ${String(e)}`;
  });
}

function persistTab(tab: Tab) {
  if (!tab.connectionId) return;
  const now = Math.floor(Date.now() / 1000);
  const persisted: PersistedTab = {
    id: tab.id,
    connection_id: tab.connectionId,
    tab_type: tab.type,
    title: tab.title,
    content: tab.type === 'table' ? encodeTableContent(tab.tableName!, tab.schemaName) : tab.content ?? null,
    position: tab.position,
    is_active: tab.isActive,
    created_at: now,
    updated_at: now,
  };
  enqueue(() => invoke('upsert_tab', { tab: persisted }));
}

function addTab(tab: Tab) {
  tabState.tabs = [...tabState.tabs, tab];
  setActive(tab.id);
  return tab.id;
}

export function addQueryTab(initialSql = '', connectionId?: string): string {
  const position = nextPosition++;
  return addTab({ id: crypto.randomUUID(), type: 'query', title: `Query ${position + 1}`,
    content: initialSql, position, isActive: false, isDirty: !connectionId && !!initialSql.trim(), connectionId });
}

export function addTableTab(tableName: string, schemaName?: string, connectionId?: string, initialViewMode?: 'data' | 'structure'): string {
  const existing = tabState.tabs.find(t => t.type === 'table' && t.tableName === tableName &&
    t.schemaName === schemaName && t.connectionId === connectionId);
  if (existing) {
    if (initialViewMode) {
      existing.viewMode = initialViewMode;
    }
    setActive(existing.id);
    return existing.id;
  }
  return addTab({ id: crypto.randomUUID(), type: 'table', title: tableName, tableName, schemaName,
    viewMode: initialViewMode ?? 'data',
    position: nextPosition++, isActive: false, connectionId });
}

export function openErdTab(): string {
  const existing = tabState.tabs.find(t => t.type === 'erd');
  if (existing) { setActive(existing.id); return existing.id; }
  return addTab({ id: crypto.randomUUID(), type: 'erd', title: 'ERD Visualizer',
    position: nextPosition++, isActive: false });
}

const closing = new Set<string>();
export async function closeTab(id: string) {
  const tab = tabState.tabs.find(t => t.id === id);
  if (!tab || tab.isBusy || closing.has(id)) return;
  closing.add(id);
  try {
    if (tab.isDirty && !await confirm(`Close ${tab.title} and discard unsaved changes?`, {
      title: 'Unsaved changes', kind: 'warning',
    })) return;
    if (tabState.tabs.find(t => t.id === id)?.isBusy) return;
    const idx = tabState.tabs.findIndex(t => t.id === id);
    tabState.tabs = tabState.tabs.filter(t => t.id !== id);
    const timer = contentTimers.get(id);
    if (timer) clearTimeout(timer);
    contentTimers.delete(id);
    if (tabState.activeTabId === id) {
      const next = tabState.tabs[Math.min(idx, tabState.tabs.length - 1)];
      tabState.activeTabId = null;
      if (next) setActive(next.id);
    }
    if (tab.connectionId) enqueue(() => invoke('delete_tab', { id }));
  } catch (e) { tabState.actionError = `Could not close tab: ${String(e)}`; }
  finally { closing.delete(id); }
}

export function setActive(id: string) {
  if (!tabState.tabs.some(t => t.id === id)) return;
  tabState.activeTabId = id;
  for (const tab of tabState.tabs) {
    tab.isActive = tab.id === id;
    persistTab(tab);
  }
}

export function updateTabContent(id: string, content: string) {
  const tab = tabState.tabs.find(t => t.id === id);
  if (!tab || tab.content === content) return;
  tab.content = content;
  tab.isDirty = !tab.connectionId;
  const timer = contentTimers.get(id);
  if (timer) clearTimeout(timer);
  contentTimers.set(id, setTimeout(() => {
    contentTimers.delete(id);
    persistTab(tab);
  }, 300));
}

export function setTabDirty(id: string, dirty: boolean) {
  const tab = tabState.tabs.find(t => t.id === id);
  if (tab) tab.isDirty = dirty;
}

export function setTabBusy(id: string, busy: boolean) {
  const tab = tabState.tabs.find(t => t.id === id);
  if (tab) tab.isBusy = busy;
}

export function renameTab(id: string, title: string) {
  const tab = tabState.tabs.find(t => t.id === id);
  if (tab) { tab.title = title; persistTab(tab); }
}

export function moveTab(fromIndex: number, toIndex: number) {
  if (fromIndex < 0 || fromIndex >= tabState.tabs.length || toIndex < 0 || toIndex >= tabState.tabs.length || fromIndex === toIndex) return;
  const newTabs = [...tabState.tabs];
  const [moved] = newTabs.splice(fromIndex, 1);
  newTabs.splice(toIndex, 0, moved);
  newTabs.forEach((t, i) => {
    t.position = i;
    persistTab(t);
  });
  tabState.tabs = newTabs;
}

export function markTabClean(id: string) { setTabDirty(id, false); }

export function selectNextTab() {
  if (tabState.tabs.length <= 1) return;
  const idx = tabState.tabs.findIndex(t => t.id === tabState.activeTabId);
  const nextIdx = idx < 0 ? 0 : (idx + 1) % tabState.tabs.length;
  setActive(tabState.tabs[nextIdx].id);
}

export function selectPrevTab() {
  if (tabState.tabs.length <= 1) return;
  const idx = tabState.tabs.findIndex(t => t.id === tabState.activeTabId);
  const prevIdx = idx < 0 ? 0 : (idx - 1 + tabState.tabs.length) % tabState.tabs.length;
  setActive(tabState.tabs[prevIdx].id);
}

export function selectTabByIndex(index: number) {
  if (index >= 0 && index < tabState.tabs.length) {
    setActive(tabState.tabs[index].id);
  }
}

export async function closeOtherTabs(keepId: string) {
  const toClose = tabState.tabs.filter(t => t.id !== keepId);
  for (const tab of toClose) {
    await closeTab(tab.id);
  }
}

export async function closeAllTabs() {
  const toClose = [...tabState.tabs];
  for (const tab of toClose) {
    await closeTab(tab.id);
  }
}

export async function closeTabsToRight(fromId: string) {
  const idx = tabState.tabs.findIndex(t => t.id === fromId);
  if (idx < 0) return;
  const toClose = tabState.tabs.slice(idx + 1);
  for (const tab of toClose) {
    await closeTab(tab.id);
  }
}

export function duplicateTab(id: string): string | null {
  const tab = tabState.tabs.find(t => t.id === id);
  if (!tab) return null;
  if (tab.type === 'query') {
    return addQueryTab(tab.content ?? '', tab.connectionId);
  } else if (tab.type === 'table' && tab.tableName) {
    return addTableTab(tab.tableName, tab.schemaName, tab.connectionId);
  }
  return null;
}

export async function flushTabPersistence() {
  for (const [id, timer] of contentTimers) {
    clearTimeout(timer);
    const tab = tabState.tabs.find(t => t.id === id);
    if (tab) persistTab(tab);
  }
  contentTimers.clear();
  await persistenceQueue;
}

export async function loadPersistedTabs(connectionId: string) {
  const request = ++generation;
  tabState.isRestoring = true;
  try {
    await flushTabPersistence();
    const persisted = await invoke<PersistedTab[]>('list_tabs', { connectionId });
    if (request !== generation) return;
    tabState.tabs = persisted.filter(p => p.tab_type === 'query' || p.tab_type === 'table').map(p => ({
      id: p.id, type: p.tab_type as TabType, title: p.title, content: p.content ?? '',
      ...(p.tab_type === 'table' ? decodeTableContent(p.content, p.title) : {}),
      position: p.position, isActive: p.is_active, connectionId,
    }));
    nextPosition = Math.max(-1, ...tabState.tabs.map(t => t.position)) + 1;
    tabState.activeTabId = null;
    const selected = tabState.tabs.find(t => t.isActive) ?? tabState.tabs[0];
    if (selected) setActive(selected.id);
  } catch (e) {
    tabState.persistenceError = `Could not restore workspace: ${String(e)}`;
  } finally {
    if (request === generation) tabState.isRestoring = false;
  }
}

export function clearTabs() {
  generation++;
  for (const timer of contentTimers.values()) clearTimeout(timer);
  contentTimers.clear();
  tabState.tabs = [];
  tabState.activeTabId = null;
  tabState.isRestoring = false;
  tabState.persistenceError = null;
  tabState.actionError = null;
  nextPosition = 0;
}

export async function canLeaveWorkspace(): Promise<boolean> {
  if (tabState.isRestoring || tabState.tabs.some(t => t.isBusy)) return false;
  if (tabState.tabs.some(t => t.isDirty) && !await confirm('Discard unsaved table changes and query drafts?', {
    title: 'Unsaved changes', kind: 'warning',
  })) return false;
  if (tabState.tabs.some(t => t.isBusy)) return false;
  await flushTabPersistence();
  return !tabState.persistenceError || await confirm(`${tabState.persistenceError}\nLeave anyway?`, {
    title: 'Workspace not saved', kind: 'warning',
  });
}
