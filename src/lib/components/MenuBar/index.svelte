<script lang="ts">
  import { onMount } from 'svelte';

  export interface MenuItem {
    label?: string;
    icon?: string;
    shortcut?: string;
    action?: () => void;
    disabled?: boolean;
    separator?: boolean;
    header?: boolean;
    checked?: boolean;
    submenu?: MenuItem[];
  }

  export interface MenuCategory {
    title: string;
    items: MenuItem[];
  }

  interface Props {
    menus: MenuCategory[];
  }

  let { menus }: Props = $props();

  let activeMenu = $state<string | null>(null);
  let focusedItemIndex = $state(-1);
  let activeSubmenuIndex = $state<number | null>(null);
  let barEl = $state<HTMLDivElement | null>(null);

  function handleMenuClick(title: string) {
    if (activeMenu === title) {
      activeMenu = null;
      focusedItemIndex = -1;
      activeSubmenuIndex = null;
    } else {
      activeMenu = title;
      focusedItemIndex = -1;
      activeSubmenuIndex = null;
    }
  }

  function handleMenuHover(title: string) {
    if (activeMenu !== null && activeMenu !== title) {
      activeMenu = title;
      focusedItemIndex = -1;
      activeSubmenuIndex = null;
    }
  }

  function closeMenu() {
    activeMenu = null;
    focusedItemIndex = -1;
    activeSubmenuIndex = null;
  }

  function executeItem(item: MenuItem) {
    if (item.disabled || item.separator) return;
    if (item.submenu && item.submenu.length > 0) return;
    if (item.action) {
      item.action();
      closeMenu();
    }
  }

  onMount(() => {
    function handleGlobalClick(e: MouseEvent) {
      if (barEl && !barEl.contains(e.target as Node)) {
        closeMenu();
      }
    }

    function handleGlobalKeyDown(e: KeyboardEvent) {
      if (!activeMenu) return;

      if (e.key === 'Escape') {
        e.preventDefault();
        closeMenu();
        return;
      }

      const currentCategory = menus.find((m) => m.title === activeMenu);
      if (!currentCategory) return;

      const interactiveIndices = currentCategory.items
        .map((item, idx) => (!item.separator && !item.header && !item.disabled ? idx : -1))
        .filter((idx) => idx !== -1);

      if (e.key === 'ArrowRight') {
        e.preventDefault();
        const currentMenuIdx = menus.findIndex((m) => m.title === activeMenu);
        const nextMenuIdx = (currentMenuIdx + 1) % menus.length;
        activeMenu = menus[nextMenuIdx].title;
        focusedItemIndex = -1;
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        const currentMenuIdx = menus.findIndex((m) => m.title === activeMenu);
        const prevMenuIdx = (currentMenuIdx - 1 + menus.length) % menus.length;
        activeMenu = menus[prevMenuIdx].title;
        focusedItemIndex = -1;
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        if (!interactiveIndices.length) return;
        const curPos = interactiveIndices.indexOf(focusedItemIndex);
        const nextPos = (curPos + 1) % interactiveIndices.length;
        focusedItemIndex = interactiveIndices[nextPos];
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        if (!interactiveIndices.length) return;
        const curPos = interactiveIndices.indexOf(focusedItemIndex);
        const prevPos = (curPos - 1 + interactiveIndices.length) % interactiveIndices.length;
        focusedItemIndex = interactiveIndices[prevPos];
      } else if (e.key === 'Enter') {
        if (focusedItemIndex >= 0 && focusedItemIndex < currentCategory.items.length) {
          const item = currentCategory.items[focusedItemIndex];
          if (!item.separator && !item.disabled && item.action) {
            e.preventDefault();
            executeItem(item);
          }
        }
      }
    }

    window.addEventListener('click', handleGlobalClick);
    window.addEventListener('keydown', handleGlobalKeyDown, true);
    return () => {
      window.removeEventListener('click', handleGlobalClick);
      window.removeEventListener('keydown', handleGlobalKeyDown, true);
    };
  });
</script>

<div class="app-menubar" bind:this={barEl} aria-label="Application menu" role="menubar">
  {#each menus as menu (menu.title)}
    {@const isOpen = activeMenu === menu.title}
    <div class="menu-top-item" class:menu-top-item--open={isOpen}>
      <button
        class="menu-trigger"
        class:menu-trigger--active={isOpen}
        onclick={() => handleMenuClick(menu.title)}
        onmouseenter={() => handleMenuHover(menu.title)}
        role="menuitem"
        aria-haspopup="true"
        aria-expanded={isOpen}
      >
        {menu.title}
      </button>

      {#if isOpen}
        <div class="menu-dropdown" role="menu">
          {#each menu.items as item, idx}
            {#if item.separator}
              <div class="menu-separator" role="separator"></div>
            {:else if item.header}
              <div class="menu-header">{item.label}</div>
            {:else}
              <div class="dropdown-item-wrapper">
                <button
                  class="dropdown-item"
                  class:dropdown-item--disabled={item.disabled}
                  class:dropdown-item--focused={focusedItemIndex === idx}
                  class:dropdown-item--active={activeSubmenuIndex === idx}
                  class:dropdown-item--has-submenu={Boolean(item.submenu?.length)}
                  disabled={item.disabled}
                  onclick={() => executeItem(item)}
                  onmouseenter={() => {
                    focusedItemIndex = idx;
                    if (item.submenu?.length) {
                      activeSubmenuIndex = idx;
                    } else {
                      activeSubmenuIndex = null;
                    }
                  }}
                  role="menuitem"
                  aria-haspopup={Boolean(item.submenu?.length)}
                  aria-expanded={activeSubmenuIndex === idx}
                >
                  <span class="dropdown-item__check">
                    {#if item.checked}✓{/if}
                  </span>
                  {#if item.icon}
                    <span class="dropdown-item__icon">{item.icon}</span>
                  {/if}
                  <span class="dropdown-item__label">{item.label ?? ''}</span>
                  {#if item.shortcut}
                    <span class="dropdown-item__shortcut">{item.shortcut}</span>
                  {/if}
                  {#if item.submenu && item.submenu.length > 0}
                    <span class="dropdown-item__arrow">›</span>
                  {/if}
                </button>

                {#if item.submenu && activeSubmenuIndex === idx}
                  <div class="menu-dropdown menu-dropdown--submenu" role="menu">
                    {#each item.submenu as subItem}
                      {#if subItem.separator}
                        <div class="menu-separator" role="separator"></div>
                      {:else if subItem.header}
                        <div class="menu-header">{subItem.label}</div>
                      {:else}
                        <button
                          class="dropdown-item"
                          class:dropdown-item--disabled={subItem.disabled}
                          disabled={subItem.disabled}
                          onclick={() => executeItem(subItem)}
                          role="menuitem"
                        >
                          <span class="dropdown-item__check">
                            {#if subItem.checked}✓{/if}
                          </span>
                          {#if subItem.icon}
                            <span class="dropdown-item__icon">{subItem.icon}</span>
                          {/if}
                          <span class="dropdown-item__label">{subItem.label ?? ''}</span>
                          {#if subItem.shortcut}
                            <span class="dropdown-item__shortcut">{subItem.shortcut}</span>
                          {/if}
                        </button>
                      {/if}
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .app-menubar {
    display: flex;
    align-items: center;
    gap: 2px;
    user-select: none;
    font-size: 0.82rem;
    -webkit-app-region: no-drag;
  }

  .menu-top-item {
    position: relative;
  }

  .menu-trigger {
    background: transparent;
    border: none;
    border-radius: 4px;
    padding: 3px 8px;
    font-size: 0.8125rem;
    font-family: inherit;
    color: var(--text-primary);
    cursor: pointer;
    transition: background 0.08s, color 0.08s;
  }

  .menu-trigger:hover {
    background: var(--bg-hover);
  }

  .menu-trigger--active {
    background: var(--bg-selected);
    color: var(--accent);
  }

  .menu-dropdown {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 9999;
    min-width: 210px;
    max-width: 320px;
    background: var(--bg-primary);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.22), 0 2px 6px rgba(0, 0, 0, 0.08);
    padding: 4px;
    display: flex;
    flex-direction: column;
    animation: menu-pop 0.08s ease-out;
  }

  :global([data-theme="light"]) .menu-dropdown,
  :global([data-theme="kanos-light"]) .menu-dropdown,
  :global([data-theme="vscode-light"]) .menu-dropdown,
  :global([data-theme="one-light"]) .menu-dropdown {
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.12), 0 2px 6px rgba(0, 0, 0, 0.05);
  }

  @keyframes menu-pop {
    from { opacity: 0; transform: translateY(-3px) scale(0.98); }
    to   { opacity: 1; transform: translateY(0) scale(1); }
  }

  .menu-separator {
    height: 1px;
    background: var(--border-subtle, var(--border));
    margin: 4px 6px;
  }

  .menu-header {
    font-size: 0.68rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-muted);
    padding: 6px 10px 3px;
    user-select: none;
  }

  .dropdown-item {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 5px 8px;
    background: transparent;
    border: none;
    border-radius: 5px;
    color: var(--text-primary);
    font-size: 0.82rem;
    font-family: inherit;
    text-align: left;
    cursor: pointer;
    transition: background 0.08s;
  }

  .dropdown-item:hover,
  .dropdown-item--focused,
  .dropdown-item--active {
    background: var(--bg-selected);
  }

  .dropdown-item__check {
    display: inline-block;
    width: 14px;
    font-size: 0.85rem;
    font-weight: 700;
    color: var(--accent);
    text-align: center;
    flex-shrink: 0;
  }

  .dropdown-item__icon {
    font-size: 0.9rem;
    width: 1.1rem;
    text-align: center;
    flex-shrink: 0;
    opacity: 0.85;
  }

  .dropdown-item__label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dropdown-item__shortcut {
    font-size: 0.72rem;
    color: var(--text-muted);
    font-family: var(--font-mono, monospace);
    margin-left: 14px;
    flex-shrink: 0;
  }

  .dropdown-item-wrapper {
    position: relative;
    width: 100%;
  }

  .menu-dropdown--submenu {
    position: absolute;
    top: -4px;
    left: calc(100% - 2px);
    min-width: 190px;
    animation: menu-pop 0.08s ease-out;
  }

  .dropdown-item__arrow {
    font-size: 0.85rem;
    color: var(--text-muted);
    margin-left: 6px;
  }

  .dropdown-item--disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
