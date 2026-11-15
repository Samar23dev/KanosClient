<script lang="ts">
  import './app.css';

  import ConnectionForm from '$lib/components/ConnectionForm/index.svelte';
  import Sidebar from '$lib/components/Sidebar/index.svelte';
  import TabBar from '$lib/components/TabBar/index.svelte';
  import QueryTab from '$lib/components/QueryEditor/QueryTab.svelte';
  import TableView from '$lib/components/TableEditor/TableView.svelte';
  import ErdViewer from '$lib/components/ErdViewer/index.svelte';
  import Toast from '$lib/components/Toast/index.svelte';
  import CommandPalette from '$lib/components/CommandPalette/index.svelte';
  import ShortcutsModal from '$lib/components/ShortcutsModal/index.svelte';
  import SchemaDiff from '$lib/components/SchemaDiff/index.svelte';
  import MenuBar, { type MenuCategory } from '$lib/components/MenuBar/index.svelte';
  import WindowControls from '$lib/components/WindowControls/index.svelte';

  import { connection, disconnect, reconnect } from '$lib/stores/connection.svelte.ts';
  import {
    tabState,
    closeTab,
    addQueryTab,
    addTableTab,
    openErdTab,
    clearTabs,
    loadPersistedTabs,
    canLeaveWorkspace,
    flushTabPersistence,
    updateTabContent,
    selectNextTab,
    selectPrevTab,
    selectTabByIndex,
    closeOtherTabs,
    closeAllTabs,
  } from '$lib/stores/tabs.svelte.ts';
  import { onMount } from 'svelte';
  import { isTauri, invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { createNativeCloseHandler } from '$lib/nativeClose';
  import {
    AVAILABLE_THEMES,
    DARK_THEMES,
    LIGHT_THEMES,
    getSavedTheme,
    saveTheme,
    isDarkTheme,
    type ThemeId,
  } from '$lib/themes';

  import { clearSchema, loadSchema } from '$lib/stores/schema.svelte.ts';
  import { defaultQueryContent, isSqlWelcomeQuery } from '$lib/queryDefaults';

  let toastRef: { show: (type: 'success' | 'error' | 'warning' | 'info', message: string, duration?: number) => void } | null = $state(null);
  let theme = $state<string>(getSavedTheme());
  let sidebarWidth = $state(240);
  let sidebarCollapsed = $state(false);
  let lastSidebarWidth = 240;
  let isDragging = $state(false);
  let commandPaletteOpen = $state(false);
  let shortcutsModalOpen = $state(false);
  let schemaDiffOpen = $state(false);
  let zoomLevel = $state(100);

  function toggleSidebar() {
    if (sidebarCollapsed) {
      sidebarWidth = lastSidebarWidth > 160 ? lastSidebarWidth : 240;
      sidebarCollapsed = false;
    } else {
      lastSidebarWidth = sidebarWidth;
      sidebarWidth = 0;
      sidebarCollapsed = true;
    }
  }

  function selectTheme(themeId: ThemeId) {
    theme = themeId;
    saveTheme(themeId);
    const thName = AVAILABLE_THEMES.find((t) => t.id === themeId)?.name ?? themeId;
    toastRef?.show('info', `Switched theme to ${thName}`, 1200);
  }

  function toggleTheme() {
    const nextTheme: ThemeId = isDarkTheme(theme) ? 'light' : 'dark';
    selectTheme(nextTheme);
  }

  function zoomIn() {
    zoomLevel = Math.min(zoomLevel + 10, 200);
    document.documentElement.style.zoom = `${zoomLevel}%`;
    toastRef?.show('info', `Zoom: ${zoomLevel}%`, 1000);
  }

  function zoomOut() {
    zoomLevel = Math.max(zoomLevel - 10, 50);
    document.documentElement.style.zoom = `${zoomLevel}%`;
    toastRef?.show('info', `Zoom: ${zoomLevel}%`, 1000);
  }

  function resetZoom() {
    zoomLevel = 100;
    document.documentElement.style.zoom = '100%';
    toastRef?.show('info', 'Zoom reset to 100%', 1000);
  }

  function toggleFullscreen() {
    if (!document.fullscreenElement) {
      document.documentElement.requestFullscreen().catch(() => {});
    } else {
      document.exitFullscreen().catch(() => {});
    }
  }

  async function createNewWindow() {
    try {
      await invoke('create_new_window');
      toastRef?.show('info', 'Opening new window…', 1200);
    } catch (e) {
      console.warn('Failed to open new window via Tauri, falling back to window.open:', e);
      window.open(window.location.href, '_blank');
    }
  }

  const isMac = typeof navigator !== 'undefined' && navigator.userAgent.includes('Mac');
  const APP_VERSION = 'v0.2.3';

  let lastMaximizeTime = 0;

  function handleHeaderMouseDown(e: MouseEvent) {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (!target) return;
    if (target.closest('button, input, textarea, select, a, .app-menubar, .window-controls, .title-btn, [data-no-drag]')) {
      return;
    }

    if (isTauri()) {
      if (e.detail === 2) {
        lastMaximizeTime = Date.now();
        getCurrentWindow().toggleMaximize().catch(() => {});
      } else if (e.detail === 1) {
        getCurrentWindow().startDragging().catch(() => {});
      }
    }
  }

  function handleHeaderDblClick(e: MouseEvent) {
    if (Date.now() - lastMaximizeTime < 600) return;
    const target = e.target as HTMLElement | null;
    if (!target) return;
    if (target.closest('button, input, textarea, select, a, .app-menubar, .window-controls, .title-btn, [data-no-drag]')) {
      return;
    }
    if (isTauri()) {
      lastMaximizeTime = Date.now();
      getCurrentWindow().toggleMaximize().catch(() => {});
    }
  }

  // Restore saved theme to document element
  $effect(() => {
    saveTheme(theme as ThemeId);
  });

  const menuCategories = $derived<MenuCategory[]>([
    {
      title: 'File',
      items: [
        { label: 'New Window', icon: '❐', shortcut: 'Ctrl+Shift+N', action: createNewWindow },
        { label: 'New Query Tab', icon: '✦', shortcut: 'Ctrl+N', action: () => openQuery('') },
        { separator: true },
        { label: 'Close Active Tab', icon: '✕', shortcut: 'Ctrl+W', disabled: !tabState.activeTabId, action: () => { if (tabState.activeTabId) void closeTab(tabState.activeTabId); } },
        { label: 'Close Other Tabs', icon: '⊘', disabled: tabState.tabs.length <= 1, action: () => { if (tabState.activeTabId) closeOtherTabs(tabState.activeTabId); } },
        { label: 'Close All Tabs', icon: '☒', disabled: tabState.tabs.length === 0, action: () => { void closeAllTabs(); } },
        { separator: true },
        { label: 'Quick Search / Palette…', icon: '⌕', shortcut: 'Ctrl+K', action: () => { commandPaletteOpen = true; } },
        { label: 'Reconnect', icon: '↺', action: () => void handleReconnect() },
        { label: 'Disconnect', icon: '⏻', shortcut: 'Ctrl+Shift+Q', action: () => void handleDisconnect() },
      ],
    },
    {
      title: 'Edit',
      items: [
        { label: 'Undo', shortcut: 'Ctrl+Z', action: () => { document.execCommand('undo'); } },
        { label: 'Redo', shortcut: 'Ctrl+Y', action: () => { document.execCommand('redo'); } },
        { separator: true },
        { label: 'Cut', shortcut: 'Ctrl+X', action: () => { document.execCommand('cut'); } },
        { label: 'Copy', shortcut: 'Ctrl+C', action: () => { document.execCommand('copy'); } },
        { label: 'Paste', shortcut: 'Ctrl+V', action: () => {
          navigator.clipboard.readText().then((txt) => {
            document.execCommand('insertText', false, txt);
          }).catch(() => {});
        } },
        { label: 'Select All', shortcut: 'Ctrl+A', action: () => { document.execCommand('selectAll'); } },
        { separator: true },
        { label: 'Format SQL', icon: '✎', shortcut: 'Ctrl+Shift+F', action: () => {
          toastRef?.show('info', 'Press Ctrl+Shift+F inside the query editor to format SQL');
        } },
      ],
    },
    {
      title: 'View',
      items: [
        { label: 'Command Palette…', icon: '⌕', shortcut: 'Ctrl+K', action: () => { commandPaletteOpen = true; } },
        { label: 'Toggle Sidebar', icon: '▥', shortcut: 'Ctrl+B', action: toggleSidebar },
        { separator: true },
        { label: 'Zoom In', icon: '🔍', shortcut: 'Ctrl+=', action: zoomIn },
        { label: 'Zoom Out', icon: '🔍', shortcut: 'Ctrl+-', action: zoomOut },
        { label: 'Reset Zoom', icon: '🔍', shortcut: 'Ctrl+0', action: resetZoom },
        { label: 'Toggle Full Screen', icon: '⛶', shortcut: 'F11', action: toggleFullscreen },
        { separator: true },
        {
          label: 'Color Theme',
          icon: isDarkTheme(theme) ? '🌙' : '☀',
          submenu: [
            { header: true, label: 'Dark Themes' },
            ...DARK_THEMES.map((t) => ({
              label: t.name,
              icon: '🌙',
              checked: theme === t.id || (t.id === 'kanos-dark' && theme === 'dark'),
              action: () => selectTheme(t.id),
            })),
            { separator: true },
            { header: true, label: 'Light Themes' },
            ...LIGHT_THEMES.map((t) => ({
              label: t.name,
              icon: '☀',
              checked: theme === t.id || (t.id === 'kanos-light' && theme === 'light'),
              action: () => selectTheme(t.id),
            })),
          ],
        },
        { separator: true },
        { label: 'ERD Visualizer', icon: '☍', action: () => openErdTab() },
        { label: 'Schema Diff & Migration…', icon: 'Δ', action: () => { schemaDiffOpen = true; } },
        { separator: true },
        { label: 'Reload Window', icon: '↻', shortcut: 'Ctrl+R', action: () => window.location.reload() },
      ],
    },
    {
      title: 'Database',
      items: [
        { label: 'Refresh Schema', icon: '↻', shortcut: 'F5', action: () => { if (connection.sessionId) void loadSchema(connection.sessionId); } },
        { label: 'ERD Visualizer', icon: '☍', action: () => openErdTab() },
        { label: 'Schema Diff & Migration…', icon: 'Δ', action: () => { schemaDiffOpen = true; } },
        { separator: true },
        { label: 'Reconnect to Database', icon: '↺', action: () => void handleReconnect() },
        { label: 'Connection Information', icon: 'ℹ', action: () => {
          const cfg = connection.activeConfig;
          if (cfg) {
            toastRef?.show('info', `Connected to: ${cfg.name ?? cfg.host ?? 'Local'} (${cfg.connection_type.toUpperCase()}) · Database: ${cfg.database ?? 'Default'}`, 4000);
          }
        } },
      ],
    },
    {
      title: 'Help',
      items: [
        { label: 'Keyboard Shortcuts', icon: '⌨', shortcut: 'Ctrl+/', action: () => { shortcutsModalOpen = true; } },
        { label: 'Documentation (GitHub)', icon: '📖', action: () => window.open('https://github.com/Samar23dev/KanosClient', '_blank') },
        { label: 'Report an Issue…', icon: '🐛', action: () => window.open('https://github.com/Samar23dev/KanosClient/issues', '_blank') },
        { label: 'Check for Updates', icon: '⟳', action: () => {
          toastRef?.show('info', `You are running the latest version: KanosClient ${APP_VERSION}`);
        } },
        { label: 'Toggle Developer Tools', icon: '🛠', shortcut: 'F12', action: () => {
          toastRef?.show('info', 'Press F12 or launch with cargo tauri dev to inspect DevTools');
        } },
        { separator: true },
        { label: 'About KanosClient', icon: '🗄', action: () => {
          toastRef?.show('info', `KanosClient ${APP_VERSION} — High-performance native database client (Tauri 2 + Svelte 5)`);
        } },
      ],
    },
  ]);

  const homeMenuCategories = $derived<MenuCategory[]>([
    {
      title: 'File',
      items: [
        { label: 'New Window', icon: '❐', shortcut: 'Ctrl+Shift+N', action: createNewWindow },
        { separator: true },
        { label: 'Exit', icon: '⏻', shortcut: 'Ctrl+Q', action: () => {
          if (isTauri()) {
            getCurrentWindow().close();
          } else {
            window.close();
          }
        } },
      ],
    },
    {
      title: 'Edit',
      items: [
        { label: 'Cut', shortcut: 'Ctrl+X', action: () => { document.execCommand('cut'); } },
        { label: 'Copy', shortcut: 'Ctrl+C', action: () => { document.execCommand('copy'); } },
        { label: 'Paste', shortcut: 'Ctrl+V', action: () => {
          navigator.clipboard.readText().then((txt) => {
            document.execCommand('insertText', false, txt);
          }).catch(() => {});
        } },
        { label: 'Select All', shortcut: 'Ctrl+A', action: () => { document.execCommand('selectAll'); } },
      ],
    },
    {
      title: 'View',
      items: [
        { label: 'Zoom In', icon: '🔍', shortcut: 'Ctrl+=', action: zoomIn },
        { label: 'Zoom Out', icon: '🔍', shortcut: 'Ctrl+-', action: zoomOut },
        { label: 'Reset Zoom', icon: '🔍', shortcut: 'Ctrl+0', action: resetZoom },
        { label: 'Toggle Full Screen', icon: '⛶', shortcut: 'F11', action: toggleFullscreen },
        { separator: true },
        {
          label: 'Color Theme',
          icon: isDarkTheme(theme) ? '🌙' : '☀',
          submenu: [
            { header: true, label: 'Dark Themes' },
            ...DARK_THEMES.map((t) => ({
              label: t.name,
              icon: '🌙',
              checked: theme === t.id || (t.id === 'kanos-dark' && theme === 'dark'),
              action: () => selectTheme(t.id),
            })),
            { separator: true },
            { header: true, label: 'Light Themes' },
            ...LIGHT_THEMES.map((t) => ({
              label: t.name,
              icon: '☀',
              checked: theme === t.id || (t.id === 'kanos-light' && theme === 'light'),
              action: () => selectTheme(t.id),
            })),
          ],
        },
        { separator: true },
        { label: 'Reload Window', icon: '↻', shortcut: 'Ctrl+R', action: () => window.location.reload() },
      ],
    },
    {
      title: 'Help',
      items: [
        { label: 'Keyboard Shortcuts', icon: '⌨', shortcut: 'Ctrl+/', action: () => { shortcutsModalOpen = true; } },
        { label: 'Documentation (GitHub)', icon: '📖', action: () => window.open('https://github.com/Samar23dev/KanosClient', '_blank') },
        { label: 'Report an Issue…', icon: '🐛', action: () => window.open('https://github.com/Samar23dev/KanosClient/issues', '_blank') },
        { label: 'Check for Updates', icon: '⟳', action: () => {
          toastRef?.show('info', `You are running the latest version: KanosClient ${APP_VERSION}`);
        } },
        { label: 'Toggle Developer Tools', icon: '🛠', shortcut: 'F12', action: () => {
          toastRef?.show('info', 'Press F12 or launch with cargo tauri dev to inspect DevTools');
        } },
        { separator: true },
        { label: 'About KanosClient', icon: '🗄', action: () => {
          toastRef?.show('info', `KanosClient ${APP_VERSION} — High-performance native database client (Tauri 2 + Svelte 5)`);
        } },
      ],
    },
  ]);

  async function handleConnected(_sid: string) {
    clearTabs();
    const savedId = connection.savedConnectionId;
    const connectionType = connection.activeConfig?.connection_type ?? 'postgres';
    if (savedId) await loadPersistedTabs(savedId);
    if (!tabState.tabs.length) {
      addQueryTab(defaultQueryContent(connectionType), savedId ?? undefined);
    } else if (connectionType === 'mongodb') {
      for (const tab of tabState.tabs) {
        if (tab.type === 'query' && isSqlWelcomeQuery(tab.content)) {
          updateTabContent(tab.id, defaultQueryContent(connectionType));
        }
      }
    }
    toastRef?.show('success', 'Connected successfully');
  }

  let leaving = $state(false);
  async function handleDisconnect() {
    if (leaving) return;
    leaving = true;
    try {
      if (!await canLeaveWorkspace()) return;
      await disconnect();
      clearTabs();
      clearSchema();
    } catch (e) { toastRef?.show('error', String(e)); }
    finally { leaving = false; }
  }

  async function handleReconnect() {
    try {
      toastRef?.show('info', 'Reconnecting to database…');
      await reconnect();
      toastRef?.show('success', 'Reconnected successfully');
      if (connection.sessionId) {
        await loadSchema(connection.sessionId);
      }
    } catch (err) {
      toastRef?.show('error', `Reconnection failed: ${String(err)}`);
    }
  }

  function openTable(tableName: string, schema?: string, viewMode?: 'data' | 'structure') {
    if (connection.sessionId && !tabState.isRestoring) addTableTab(tableName, schema, connection.savedConnectionId ?? undefined, viewMode);
  }

  function openQuery(sql: string) {
    if (connection.sessionId && !tabState.isRestoring) addQueryTab(sql, connection.savedConnectionId ?? undefined);
  }

  function handleKeyDown(e: KeyboardEvent) {
    const isCmdOrCtrl = e.ctrlKey || e.metaKey;

    // F5: Refresh schema when connected
    if (e.key === 'F5' && connection.sessionId) {
      e.preventDefault();
      void loadSchema(connection.sessionId);
      toastRef?.show('info', 'Refreshing schema…');
      return;
    }

    // Fullscreen: F11
    if (e.key === 'F11') {
      e.preventDefault();
      toggleFullscreen();
      return;
    }

    if (!isCmdOrCtrl) return;

    // Global Window & Zoom Shortcuts:
    if (e.shiftKey && (e.key === 'n' || e.key === 'N')) {
      e.preventDefault();
      void createNewWindow();
      return;
    }
    if (e.key === '=' || e.key === '+') {
      e.preventDefault();
      zoomIn();
      return;
    }
    if (e.key === '-') {
      e.preventDefault();
      zoomOut();
      return;
    }
    if (e.key === '0') {
      e.preventDefault();
      resetZoom();
      return;
    }

    if (connection.sessionId) {
      const key = e.key.toLowerCase();

      // Disconnect: Ctrl+Shift+Q
      if (e.shiftKey && key === 'q') {
        e.preventDefault();
        void handleDisconnect();
        return;
      }

      // New Query Tab: Ctrl+T or Ctrl+N (without shift)
      if (!e.shiftKey && (key === 't' || key === 'n')) {
        e.preventDefault();
        openQuery('');
        return;
      }

      // Close Active Tab: Ctrl+W
      if (key === 'w') {
        e.preventDefault();
        if (tabState.activeTabId) void closeTab(tabState.activeTabId);
        return;
      }

      // Toggle Sidebar: Ctrl+B
      if (key === 'b') {
        e.preventDefault();
        toggleSidebar();
        return;
      }

      // Refresh Schema: Ctrl+R
      if (key === 'r' && !e.shiftKey) {
        e.preventDefault();
        void loadSchema(connection.sessionId);
        toastRef?.show('info', 'Refreshing schema…');
        return;
      }

      // Prevent browser save: Ctrl+S
      if (key === 's') {
        e.preventDefault();
        return;
      }

      // Tab navigation: Ctrl+Tab, Ctrl+Shift+Tab
      if (e.key === 'Tab') {
        e.preventDefault();
        if (e.shiftKey) {
          selectPrevTab();
        } else {
          selectNextTab();
        }
        return;
      }
      if (e.key === 'PageDown') {
        e.preventDefault();
        selectNextTab();
        return;
      }
      if (e.key === 'PageUp') {
        e.preventDefault();
        selectPrevTab();
        return;
      }

      // Number keys 1-9 to switch to tab
      if (/^[1-9]$/.test(e.key)) {
        e.preventDefault();
        const tabNum = parseInt(e.key, 10);
        if (tabNum === 9) {
          selectTabByIndex(tabState.tabs.length - 1);
        } else {
          selectTabByIndex(tabNum - 1);
        }
        return;
      }

      // Command palette: Ctrl+K or Ctrl+Shift+P
      if (key === 'k' || (key === 'p' && e.shiftKey)) {
        e.preventDefault();
        commandPaletteOpen = !commandPaletteOpen;
        return;
      }
    }

    // Global Shortcuts (even before connection):
    if (e.key === '/') {
      e.preventDefault();
      shortcutsModalOpen = !shortcutsModalOpen;
      return;
    }
  }


  onMount(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const nativeWindow = getCurrentWindow();
    const handler = createNativeCloseHandler({
      isLeaving: () => leaving,
      setLeaving: value => { leaving = value; },
      canLeave: async () => !connection.isConnecting && await canLeaveWorkspace(),
      flush: flushTabPersistence,
      destroy: () => nativeWindow.destroy(),
      onError: error => { toastRef?.show('error', `Could not close the window: ${String(error)}`); },
      onBlocked: () => {
        if (connection.isConnecting || tabState.isRestoring || tabState.tabs.some(t => t.isBusy)) toastRef?.show('warning', 'Wait for the current operation to finish before closing.');
      },
    });
    nativeWindow.onCloseRequested(handler).then(stop => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(error => { toastRef?.show('error', `Native close protection is unavailable: ${String(error)}`); });
    return () => { disposed = true; unlisten?.(); };
  });

  function handleBeforeUnload(e: BeforeUnloadEvent) {
    if (isTauri() && leaving) return;
    if (tabState.tabs.some(t => t.isDirty || t.isBusy)) {
      e.preventDefault();
      e.returnValue = '';
    }
  }

  // Sidebar resize
  function startSidebarDrag(e: MouseEvent) {
    isDragging = true;
    const startX = e.clientX;
    const startWidth = sidebarWidth;

    function onMove(mv: MouseEvent) {
      const delta = mv.clientX - startX;
      sidebarWidth = Math.max(160, Math.min(500, startWidth + delta));
    }

    function onUp() {
      isDragging = false;
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    }

    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svelte:window onkeydown={handleKeyDown} onbeforeunload={handleBeforeUnload} />
<div class="kanos-app">
  {#if !connection.sessionId}
    <!-- Connection screen -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="splash-header top-nav top-nav--splash"
      class:top-nav--mac={isMac}
      onmousedown={handleHeaderMouseDown}
      ondblclick={handleHeaderDblClick}
    >
      <div class="top-nav__left">
        <span class="app-logo">
          <svg width="17" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
            <ellipse cx="12" cy="5" rx="8" ry="3" />
            <path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3" />
          </svg>
          KanosClient
        </span>
        <MenuBar menus={homeMenuCategories} />
      </div>
      <div class="top-nav__actions">
        <button class="title-btn" onclick={() => { shortcutsModalOpen = true; }} title="Keyboard shortcuts (Ctrl+/)" aria-label="Keyboard shortcuts">
          ⌨
        </button>
        <button class="title-btn" onclick={toggleTheme} aria-label={isDarkTheme(theme) ? 'Switch to light theme' : 'Switch to dark theme'} title={isDarkTheme(theme) ? 'Switch to light theme' : 'Switch to dark theme'}>
          {isDarkTheme(theme) ? '☀' : '🌙'}
        </button>
        <WindowControls />
      </div>
    </div>
    <div class="splash-content">
      <ConnectionForm
        onConnected={handleConnected}
        toast={toastRef ?? undefined}
      />
    </div>
  {:else}
    <!-- Workspace layout -->
    <div class="workspace">
      <!-- Title bar -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="title-bar top-nav top-nav--workspace"
        class:title-bar--production={connection.activeConfig?.environment === 'production'}
        class:top-nav--mac={isMac}
        onmousedown={handleHeaderMouseDown}
        ondblclick={handleHeaderDblClick}
      >
        <div class="top-nav__left">
          <span class="app-logo">
            <svg width="17" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
              <ellipse cx="12" cy="5" rx="8" ry="3" />
              <path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3" />
            </svg>
            KanosClient
          </span>
          <MenuBar menus={menuCategories} />
          <span class="title-bar__sep">|</span>
          <span class="title-bar__conn">
            {connection.activeConfig?.name ?? connection.activeConfig?.host ?? 'Connected'}
          </span>
          <span class="title-bar__badge">
            {connection.activeConfig?.connection_type ?? ''}
          </span>
          {#if connection.activeConfig?.environment}
            <span class="title-bar__env-badge title-bar__env-badge--{connection.activeConfig.environment}">
              {#if connection.activeConfig.environment === 'production'}⚠ {/if}{connection.activeConfig.environment.toUpperCase()}
            </span>
          {/if}
        </div>
        <div class="top-nav__actions">
          <button class="title-btn" onclick={toggleSidebar} title="Toggle sidebar (Ctrl+B)" aria-label="Toggle sidebar">
            ▥
          </button>
          <button class="title-btn title-btn--palette" onclick={() => { commandPaletteOpen = true; }} title="Command palette (Ctrl+K)" aria-label="Open command palette">
            ⌕ <kbd>Ctrl K</kbd>
          </button>
          <button class="title-btn" onclick={() => { shortcutsModalOpen = true; }} title="Keyboard shortcuts (Ctrl+/)" aria-label="Keyboard shortcuts">
            ⌨
          </button>
          <button class="title-btn" onclick={() => { schemaDiffOpen = true; }} title="Schema Diff & Migration Generator" aria-label="Schema diff">
            Δ Diff
          </button>
          <button class="title-btn" onclick={toggleTheme} aria-label={isDarkTheme(theme) ? 'Switch to light theme' : 'Switch to dark theme'} title={isDarkTheme(theme) ? 'Switch to light theme' : 'Switch to dark theme'}>
            {isDarkTheme(theme) ? '☀' : '🌙'}
          </button>
          <button class="title-btn title-btn--reconnect" onclick={handleReconnect} disabled={connection.isReconnecting || leaving || tabState.tabs.some(t => t.isBusy)} title="Reconnect to database" aria-label="Reconnect">
            {connection.isReconnecting ? `↻ Retry (${connection.reconnectAttempt}/3)` : '↺ Reconnect'}
          </button>
          <button class="title-btn title-btn--disconnect" onclick={handleDisconnect} disabled={leaving || tabState.tabs.some(t => t.isBusy)}>
            ⏻ Disconnect
          </button>
          <WindowControls />
        </div>
      </div>

      <!-- Main area -->
      {#if connection.isReconnecting}
        <div class="workspace-reconnecting" role="status">
          <span class="reconnect-spinner">↻</span>
          <span>Reconnecting to database (Attempt {connection.reconnectAttempt} of 3)…</span>
        </div>
      {/if}
      {#if connection.activeConfig?.connection_type !== 'sqlite'}
        <div class="workspace-warning" role="status">Remote database drivers are experimental and not production-ready. Verify behavior with disposable data.</div>
      {/if}
      <div class="workspace__body" inert={leaving}>
        <!-- Sidebar -->
        {#if !sidebarCollapsed}
          <aside class="workspace__sidebar" style="width: {sidebarWidth}px">
            <Sidebar
              sessionId={connection.sessionId}
              connectionType={connection.activeConfig?.connection_type ?? 'postgres'}
              connectionId={connection.savedConnectionId ?? undefined}
              onOpenTable={openTable}
              onOpenQuery={openQuery}
              onOpenErd={() => openErdTab()}
            />
          </aside>

          <!-- Focusable ARIA window splitter; arrow keys adjust its value. -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
          <div
            class="sidebar-resize-handle"
            class:sidebar-resize-handle--dragging={isDragging}
            onmousedown={startSidebarDrag}
            role="separator"
            tabindex="0"
            aria-valuemin={160}
            aria-valuemax={500}
            aria-valuenow={sidebarWidth}
            onkeydown={(e) => {
              if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
                e.preventDefault();
                sidebarWidth = Math.max(160, Math.min(500, sidebarWidth + (e.key === 'ArrowRight' ? 10 : -10)));
              }
            }}
            aria-orientation="vertical"
            aria-label="Resize sidebar"
          ></div>
        {/if}

        <!-- Content area -->
        <main class="workspace__content">
          <!-- Tab bar -->
          <TabBar connectionId={connection.savedConnectionId ?? undefined} />

          <!-- Active tab content -->
          <div class="workspace__tab-content">
            {#if tabState.persistenceError}<div role="alert">{tabState.persistenceError}</div>{/if}
            {#if tabState.actionError}<div role="alert">{tabState.actionError}</div>{/if}
            {#if tabState.isRestoring}
              <div class="workspace__empty">Restoring workspace…</div>
            {:else if tabState.tabs.length === 0}
              <div class="workspace__empty">
                <p>Click + to open a new query tab, or select a table from the sidebar.</p>
              </div>
            {:else}
              {#each tabState.tabs as tab (tab.id)}
                <div class="tab-pane" class:tab-pane--active={tab.id === tabState.activeTabId}>
                  {#if tab.type === 'query'}
                    <QueryTab
                      {theme}
                      tabId={tab.id}
                      sessionId={connection.sessionId}
                      connectionId={tab.connectionId}
                      readOnly={connection.activeConfig?.read_only_mode ?? false}
                      initialSql={tab.content ?? ''}
                      connectionType={connection.activeConfig?.connection_type ?? 'postgres'}
                    />
                  {:else if tab.type === 'table'}
                    <TableView
                      tabId={tab.id}
                      readOnly={connection.activeConfig?.read_only_mode ?? false}
                      sessionId={connection.sessionId}
                      tableName={tab.tableName ?? ''}
                      schemaName={tab.schemaName}
                      initialViewMode={tab.viewMode ?? 'data'}
                      connectionType={connection.activeConfig?.connection_type ?? 'postgres'}
                      onNavigateFk={(targetTable, _targetColumn, _val, targetSchema) => {
                        openTable(targetTable, targetSchema);
                      }}
                    />
                  {:else if tab.type === 'erd'}
                    <ErdViewer
                      sessionId={connection.sessionId}
                      onOpenTable={openTable}
                    />
                  {/if}
                </div>
              {/each}
            {/if}
          </div>
        </main>
      </div>
    </div>
  {/if}

  <Toast bind:this={toastRef} />

  <!-- Command Palette — mounted globally, only shown when connected -->
  {#if connection.sessionId}
    <CommandPalette
      open={commandPaletteOpen}
      onClose={() => { commandPaletteOpen = false; }}
      onOpenTable={openTable}
      onNewQuery={() => openQuery('')}
      onOpenErd={() => openErdTab()}
      onOpenShortcuts={() => { shortcutsModalOpen = true; }}
      onOpenDiff={() => { schemaDiffOpen = true; }}
      onRefreshSchema={() => { if (connection.sessionId) void loadSchema(connection.sessionId); }}
      onSelectTheme={(thId: ThemeId) => selectTheme(thId)}
      onNewWindow={createNewWindow}
      onToggleSidebar={toggleSidebar}
      onToggleFullscreen={toggleFullscreen}
      onZoomIn={zoomIn}
      onZoomOut={zoomOut}
      onResetZoom={resetZoom}
    />
  {/if}

  <!-- Keyboard Shortcuts Modal -->
  <ShortcutsModal
    open={shortcutsModalOpen}
    onClose={() => { shortcutsModalOpen = false; }}
  />

  <!-- Schema Diff & Migration Generator Modal -->
  {#if connection.sessionId}
    <SchemaDiff
      open={schemaDiffOpen}
      sessionId={connection.sessionId}
      connectionType={connection.activeConfig?.connection_type ?? 'generic'}
      onClose={() => { schemaDiffOpen = false; }}
      onOpenQuery={openQuery}
    />
  {/if}
</div>

<style>
  .workspace-warning { padding: 0.375rem 0.875rem; font-size: 0.75rem; color: #fbbf24; background: var(--bg-secondary); border-bottom: 1px solid var(--border); }
  .kanos-app {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
    background: var(--bg-primary);
    color: var(--text-primary);
  }

  /* --- Unified Top Navigation / Title Bar --- */
  .top-nav {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 38px;
    min-height: 38px;
    padding: 0 0.875rem;
    background: var(--bg-secondary);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
    user-select: none;
    z-index: 100;
  }

  .top-nav--mac {
    padding-left: 72px;
  }

  .top-nav__left {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .top-nav__actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-left: auto;
    flex-shrink: 0;
  }

  .app-logo {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 0.9375rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--text-primary);
    flex-shrink: 0;
  }

  .splash-header {
    height: 38px;
  }

  .splash-content {
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }

  /* --- Workspace --- */
  .workspace {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }

  .title-bar {
    height: 38px;
  }

  .title-bar__sep  { color: var(--border); }
  .title-bar__conn { font-size: 0.875rem; color: var(--text-primary); white-space: nowrap; }
  .title-bar__badge {
    font-size: 0.6875rem;
    background: var(--bg-selected);
    color: var(--accent);
    border: 1px solid var(--accent);
    opacity: 0.9;
    padding: 0.0625rem 0.375rem;
    border-radius: 10px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .title-bar--production {
    border-bottom: 2px solid #ef4444;
    background: linear-gradient(90deg, rgba(239, 68, 68, 0.08) 0%, var(--bg-secondary) 30%);
  }

  .title-bar__env-badge {
    font-size: 0.65rem;
    font-weight: 700;
    padding: 0.0625rem 0.4rem;
    border-radius: 4px;
    letter-spacing: 0.05em;
  }

  .title-bar__env-badge--production {
    background: #ef4444;
    color: #fff;
  }

  .title-bar__env-badge--staging {
    background: #f59e0b;
    color: #000;
  }

  .title-bar__env-badge--dev,
  .title-bar__env-badge--local {
    background: #10b981;
    color: #fff;
  }

  .title-btn {
    background: none;
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.25rem 0.625rem;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 0.8125rem;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    transition: background 0.08s, color 0.08s, border-color 0.08s;
  }
  .title-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
    border-color: var(--accent);
  }
  .title-btn--disconnect { color: #f87171; border-color: rgba(248,113,113,0.3); }
  .title-btn--disconnect:hover { background: rgba(248,113,113,0.08); border-color: #f87171; }
  .title-btn--palette { display: flex; align-items: center; gap: 0.3rem; }
  .title-btn--palette kbd {
    font-size: 0.65rem;
    padding: 1px 4px;
    border-radius: 3px;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    color: var(--text-muted);
    font-family: inherit;
    pointer-events: none;
  }

  .workspace__body {
    flex: 1;
    display: flex;
    overflow: hidden;
  }

  .workspace__sidebar {
    flex-shrink: 0;
    overflow: hidden;
    min-width: 160px;
    max-width: 500px;
  }

  .sidebar-resize-handle {
    width: 4px;
    background: var(--border);
    cursor: col-resize;
    flex-shrink: 0;
    transition: background 0.15s;
  }
  .sidebar-resize-handle:hover,
  .sidebar-resize-handle--dragging { background: var(--accent); }

  .workspace__content {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-width: 0;
  }

  .workspace__tab-content {
    flex: 1;
    overflow: hidden;
    position: relative;
  }

  .workspace__empty {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    color: var(--text-muted);
    font-size: 0.9375rem;
  }

  .tab-pane {
    display: none;
    height: 100%;
    overflow: hidden;
  }

  .tab-pane--active {
    display: flex;
    flex-direction: column;
  }

  .workspace-reconnecting {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 14px;
    background: var(--bg-selected);
    color: var(--accent);
    border-bottom: 1px solid var(--border);
    font-size: 0.8125rem;
    font-weight: 500;
  }

  .reconnect-spinner {
    display: inline-block;
    animation: spin 1s linear infinite;
    font-size: 1rem;
    line-height: 1;
  }

  @keyframes spin {
    from { transform: rotate(0deg); }
    to { transform: rotate(360deg); }
  }
</style>
