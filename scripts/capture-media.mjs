import { existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { createServer } from 'vite';

const root = fileURLToPath(new URL('../', import.meta.url));
const docsDir = fileURLToPath(new URL('../docs/screenshots/', import.meta.url));
const framesDir = fileURLToPath(new URL('../docs/screenshots/frames/', import.meta.url));

mkdirSync(docsDir, { recursive: true });
mkdirSync(framesDir, { recursive: true });

const server = await createServer({ root, server: { port: 0, strictPort: false, host: '127.0.0.1' } });
await server.listen();
const address = server.httpServer.address();
const baseUrl = `http://127.0.0.1:${address.port}`;

const executablePath = process.env.KANOS_BROWSER_PATH || (existsSync('/usr/bin/google-chrome') ? '/usr/bin/google-chrome' : undefined);
const browserConfig = mkdtempSync(join(tmpdir(), 'kanos-media-config-'));
const browser = await chromium.launch({
  executablePath,
  headless: true,
  env: { ...process.env, XDG_CONFIG_HOME: browserConfig },
  args: ['--no-sandbox', '--disable-dev-shm-usage', '--font-render-hinting=none'],
});

async function createPage(theme = 'dark') {
  const context = await browser.newContext({
    viewport: { width: 1400, height: 880 },
    deviceScaleFactor: 2, // Retina / 4K crispness
  });
  const page = await context.newPage();
  page.setDefaultTimeout(8000);

  await page.addInitScript(({ theme }) => {
    if (theme) localStorage.setItem('kanos-theme', theme);
    const saved = [
      {
        id: 'saved-sqlite',
        name: 'E-Commerce Store (SQLite)',
        config_json: JSON.stringify({
          id: 'saved-sqlite',
          name: 'E-Commerce Store (SQLite)',
          connection_type: 'sqlite',
          host: '/home/developer/projects/store.db',
          socket_path_enabled: false,
          read_only_mode: false,
          trust_server_certificate: false,
        }),
        created_at: 1,
        updated_at: 1,
      },
      {
        id: 'saved-pg',
        name: 'Analytics Warehouse (PostgreSQL)',
        config_json: JSON.stringify({
          id: 'saved-pg',
          name: 'Analytics Warehouse (PostgreSQL)',
          connection_type: 'postgres',
          host: 'db.internal.kanos.io',
          port: 5432,
          database: 'warehouse',
          username: 'kanos_admin',
          socket_path_enabled: false,
          read_only_mode: true,
          trust_server_certificate: false,
        }),
        created_at: 2,
        updated_at: 2,
      },
    ];

    window.isTauri = true;
    window.__testCalls = [];
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
    let callbackId = 0;
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      transformCallback: () => ++callbackId,
      unregisterCallback: () => {},
      invoke: async (command, args) => {
        window.__testCalls.push({ command, args });
        if (command === 'list_connections') return saved;
        if (command === 'test_connection') {
          return { version_string: 'SQLite 3.45.1 (bundled native)', connection_type: 'sqlite', default_schema: 'main' };
        }
        if (command === 'connect') return 'session-demo';
        if (command === 'list_tables') {
          return [
            { name: 'users', schema: 'main', entity_type: 'table' },
            { name: 'orders', schema: 'main', entity_type: 'table' },
            { name: 'order_items', schema: 'main', entity_type: 'table' },
            { name: 'products', schema: 'main', entity_type: 'table' },
            { name: 'categories', schema: 'main', entity_type: 'table' },
          ];
        }
        if (command === 'list_databases') return ['main'];
        if (command === 'get_primary_keys') return ['id'];
        if (command === 'list_indexes') {
          return [
            {
              name: 'idx_orders_user_id',
              table: 'orders',
              columns: [{ name: 'user_id', ordinal_position: 1 }],
              unique: false,
              primary: false,
            },
            {
              name: 'sqlite_autoindex_orders_1',
              table: 'orders',
              columns: [{ name: 'id', ordinal_position: 0 }],
              unique: true,
              primary: true,
            },
          ];
        }
        if (command === 'list_relations') {
          const table = args?.table;
          if (table === 'orders') {
            return [{ from_table: 'orders', from_column: 'user_id', to_table: 'users', to_column: 'id' }];
          }
          if (table === 'order_items') {
            return [
              { from_table: 'order_items', from_column: 'order_id', to_table: 'orders', to_column: 'id' },
              { from_table: 'order_items', from_column: 'product_id', to_table: 'products', to_column: 'id' },
            ];
          }
          if (table === 'products') {
            return [{ from_table: 'products', from_column: 'category_id', to_table: 'categories', to_column: 'id' }];
          }
          return [];
        }
        if (command === 'list_columns') {
          const table = args?.table;
          if (table === 'users') {
            return [
              { column_name: 'id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 0 },
              { column_name: 'email', data_type: 'VARCHAR(255)', nullable: false, generated: false, has_default: false, ordinal_position: 1 },
              { column_name: 'full_name', data_type: 'VARCHAR(120)', nullable: false, generated: false, has_default: false, ordinal_position: 2 },
              { column_name: 'role', data_type: 'VARCHAR(30)', nullable: false, generated: false, has_default: true, ordinal_position: 3 },
              { column_name: 'created_at', data_type: 'DATETIME', nullable: false, generated: false, has_default: true, ordinal_position: 4 },
            ];
          }
          if (table === 'orders') {
            return [
              { column_name: 'id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 0 },
              { column_name: 'user_id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 1 },
              { column_name: 'total_amount', data_type: 'DECIMAL(10,2)', nullable: false, generated: false, has_default: false, ordinal_position: 2 },
              { column_name: 'status', data_type: 'VARCHAR(30)', nullable: false, generated: false, has_default: true, ordinal_position: 3 },
              { column_name: 'order_date', data_type: 'DATETIME', nullable: false, generated: false, has_default: true, ordinal_position: 4 },
            ];
          }
          if (table === 'order_items') {
            return [
              { column_name: 'id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 0 },
              { column_name: 'order_id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 1 },
              { column_name: 'product_id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 2 },
              { column_name: 'quantity', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 3 },
              { column_name: 'unit_price', data_type: 'DECIMAL(10,2)', nullable: false, generated: false, has_default: false, ordinal_position: 4 },
            ];
          }
          if (table === 'products') {
            return [
              { column_name: 'id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 0 },
              { column_name: 'name', data_type: 'VARCHAR(150)', nullable: false, generated: false, has_default: false, ordinal_position: 1 },
              { column_name: 'category_id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 2 },
              { column_name: 'price', data_type: 'DECIMAL(10,2)', nullable: false, generated: false, has_default: false, ordinal_position: 3 },
              { column_name: 'stock_count', data_type: 'INTEGER', nullable: false, generated: false, has_default: true, ordinal_position: 4 },
            ];
          }
          // categories
          return [
            { column_name: 'id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 0 },
            { column_name: 'name', data_type: 'VARCHAR(80)', nullable: false, generated: false, has_default: false, ordinal_position: 1 },
            { column_name: 'slug', data_type: 'VARCHAR(80)', nullable: false, generated: false, has_default: false, ordinal_position: 2 },
          ];
        }
        if (command === 'select_top') {
          const table = args?.params?.table;
          if (table === 'orders') {
            return {
              fields: [
                { name: 'id', data_type: 'INTEGER' },
                { name: 'user_id', data_type: 'INTEGER' },
                { name: 'total_amount', data_type: 'DECIMAL(10,2)' },
                { name: 'status', data_type: 'VARCHAR(30)' },
                { name: 'order_date', data_type: 'DATETIME' },
              ],
              rows: [
                [101, 1, 249.99, 'delivered', '2026-11-14 10:20:00'],
                [102, 2, 89.50, 'processing', '2026-11-14 12:45:00'],
                [103, 1, 1240.00, 'shipped', '2026-11-15 08:10:00'],
                [104, 3, 45.00, 'pending', '2026-11-15 09:05:00'],
                [105, 4, 380.20, 'delivered', '2026-11-15 09:30:00'],
              ],
              row_count: 5,
              execution_time_ms: 1.15,
            };
          }
          return {
            fields: [
              { name: 'id', data_type: 'INTEGER' },
              { name: 'full_name', data_type: 'VARCHAR' },
              { name: 'email', data_type: 'VARCHAR' },
              { name: 'role', data_type: 'VARCHAR' },
              { name: 'created_at', data_type: 'DATETIME' },
            ],
            rows: [
              [1, 'Alice Walker', 'alice@acme.dev', 'admin', '2026-11-01 10:00:00'],
              [2, 'Bob O\'Connor', 'bob@cybernet.io', 'analyst', '2026-11-03 14:30:00'],
              [3, 'Charlie Zhang', 'charlie@kanos.tech', 'engineer', '2026-11-05 09:15:00'],
              [4, 'Diana Prince', 'diana@themyscira.gov', 'manager', '2026-11-10 16:45:00'],
            ],
            row_count: 4,
            execution_time_ms: 0.98,
          };
        }
        if (command === 'execute_query') {
          return [
            {
              fields: [
                { name: 'customer_id', data_type: 'INTEGER' },
                { name: 'full_name', data_type: 'VARCHAR(120)' },
                { name: 'total_orders', data_type: 'INTEGER' },
                { name: 'lifetime_spent', data_type: 'DECIMAL(10,2)' },
              ],
              rows: [
                [1, 'Alice Walker', 14, 3840.50],
                [4, 'Diana Prince', 9, 2410.00],
                [2, 'Bob O\'Connor', 6, 1250.75],
                [3, 'Charlie Zhang', 3, 540.20],
              ],
              row_count: 4,
              affected_rows: null,
              execution_time_ms: 1.42,
            },
          ];
        }
        if (command === 'list_tabs' || command.startsWith('list_')) return [];
        if (command === 'plugin:event|listen') return callbackId;
        if (command === 'plugin:window|is_maximized') return false;
        if (command.startsWith('plugin:window|')) return null;
        return null;
      },
    };
  }, { theme });

  await page.goto(baseUrl);
  await page.waitForLoadState('networkidle');
  return { context, page };
}

console.log('📸 1. Capturing Connection Screens (Light & Dark)...');

// Connection Hub (Light)
{
  const { context, page } = await createPage('light');
  await page.locator('.splash-header').waitFor();
  await page.screenshot({ path: join(docsDir, 'connection-light.png') });
  await context.close();
}

// Connection Hub (Dark)
{
  const { context, page } = await createPage('dark');
  await page.locator('.splash-header').waitFor();
  await page.screenshot({ path: join(docsDir, 'connection-dark.png') });
  await context.close();
}

console.log('📸 2. Capturing SQL Query Workspaces (Light & Dark)...');

const sampleQuery = `-- E-Commerce Revenue and Customer Analytics\nSELECT\n  u.id AS customer_id,\n  u.full_name,\n  COUNT(o.id) AS total_orders,\n  SUM(o.total_amount) AS lifetime_spent\nFROM users u\nJOIN orders o ON o.user_id = u.id\nGROUP BY u.id, u.full_name\nORDER BY lifetime_spent DESC;`;

// SQL Editor (Light)
{
  const { context, page } = await createPage('light');
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.cm-content').waitFor();

  await page.locator('.cm-content').fill(sampleQuery);
  await page.locator('button.toolbar-btn--primary').click();
  await page.locator('.results-grid, .grid-container, table, [role="grid"]').first().waitFor();
  await page.waitForTimeout(500);

  await page.screenshot({ path: join(docsDir, 'workspace-query-light.png') });
  await context.close();
}

// SQL Editor (Dark)
{
  const { context, page } = await createPage('dark');
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.cm-content').waitFor();

  await page.locator('.cm-content').fill(sampleQuery);
  await page.locator('button.toolbar-btn--primary').click();
  await page.locator('.results-grid, .grid-container, table, [role="grid"]').first().waitFor();
  await page.waitForTimeout(500);

  await page.screenshot({ path: join(docsDir, 'workspace-query-dark.png') });
  await context.close();
}

console.log('📸 3. Capturing Interactive ERD Diagram (Light & Dark)...');

// ERD Visualizer (Light)
{
  const { context, page } = await createPage('light');
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.cm-content').waitFor();

  await page.locator('.sidebar__erd-btn').waitFor({ state: 'visible' });
  await page.locator('.sidebar__erd-btn').click();
  await page.locator('.erd-canvas, .erd-toolbar').first().waitFor();
  await page.waitForTimeout(600);

  await page.screenshot({ path: join(docsDir, 'erd-visualizer-light.png') });
  await context.close();
}

// ERD Visualizer (Dark)
{
  const { context, page } = await createPage('dark');
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.cm-content').waitFor();

  await page.locator('.sidebar__erd-btn').waitFor({ state: 'visible' });
  await page.locator('.sidebar__erd-btn').click();
  await page.locator('.erd-canvas, .erd-toolbar').first().waitFor();
  await page.waitForTimeout(600);

  await page.screenshot({ path: join(docsDir, 'erd-visualizer-dark.png') });
  await context.close();
}

console.log('📸 4. Capturing Table Editor & Table Structure (Light & Dark)...');

// Table View & Inline Cell Editing (Light)
{
  const { context, page } = await createPage('light');
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.sidebar__entity-name', { hasText: 'orders' }).click();
  await page.locator('.grid-container, table, [role="grid"], .table-view').first().waitFor();
  await page.waitForTimeout(500);

  const firstDataCell = page.locator('.grid-cell, td, [role="gridcell"]').filter({ hasText: 'processing' }).first();
  if (await firstDataCell.count()) {
    await firstDataCell.dblclick();
    await page.locator('#cell-editor-value').fill('shipped');
    await page.getByRole('button', { name: 'Set value' }).click();
    await page.waitForTimeout(300);
  }

  await page.screenshot({ path: join(docsDir, 'table-editor-light.png') });
  await context.close();
}

// Table Structure / Schema Definition (Light)
{
  const { context, page } = await createPage('light');
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.sidebar__entity-name', { hasText: 'orders' }).click();
  await page.locator('.grid-container, table, [role="grid"], .table-view').first().waitFor();
  await page.waitForTimeout(400);

  await page.getByRole('button', { name: 'Structure' }).click();
  await page.locator('.structure-view').waitFor();
  await page.waitForTimeout(500);

  await page.screenshot({ path: join(docsDir, 'table-structure-light.png') });
  await context.close();
}

// Table View (Dark)
{
  const { context, page } = await createPage('dark');
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.sidebar__entity-name', { hasText: 'orders' }).click();
  await page.locator('.grid-container, table, [role="grid"], .table-view').first().waitFor();
  await page.waitForTimeout(500);

  const firstDataCell = page.locator('.grid-cell, td, [role="gridcell"]').filter({ hasText: 'processing' }).first();
  if (await firstDataCell.count()) {
    await firstDataCell.dblclick();
    await page.locator('#cell-editor-value').fill('shipped');
    await page.getByRole('button', { name: 'Set value' }).click();
    await page.waitForTimeout(300);
  }

  await page.screenshot({ path: join(docsDir, 'table-editor-dark.png') });
  await context.close();
}

console.log('📸 5. Capturing Command Palette & Shortcuts Modal (Light & Dark)...');

// Command Palette (Light)
{
  const { context, page } = await createPage('light');
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.cm-content').waitFor();

  await page.locator('.title-btn--palette').click();
  await page.locator('.cp-panel').waitFor();
  await page.locator('.cp-input').fill('theme');
  await page.waitForTimeout(300);

  await page.screenshot({ path: join(docsDir, 'command-palette-light.png') });
  await page.screenshot({ path: join(docsDir, 'command-palette.png') });
  await context.close();
}

// Shortcuts Modal (Light)
{
  const { context, page } = await createPage('light');
  await page.getByRole('button', { name: 'Keyboard shortcuts' }).click();
  await page.locator('div[role="dialog"]').waitFor();
  await page.screenshot({ path: join(docsDir, 'shortcuts-modal.png') });
  await context.close();
}

console.log('🎬 6. Recording punchy Light Mode walkthrough frames for demo GIF...');

// Animated Demo GIF across core features (Light Mode Primary):
{
  const { context, page } = await createPage('light');
  let frame = 1;
  const snap = async (delay = 200) => {
    await page.waitForTimeout(delay);
    await page.screenshot({ path: join(framesDir, `frame-${String(frame++).padStart(3, '0')}.png`) });
  };

  // 1: Splash screen (Punchy Light Mode)
  await page.locator('.splash-header').waitFor();
  await snap(400);

  // 2: Connect & Enter Workspace
  await page.getByRole('button', { name: 'E-Commerce Store (SQLite)', exact: false }).first().click();
  await snap(300);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.locator('.cm-content').waitFor();

  // 3: Run SQL Query & display populated results grid in bottom viewer
  await page.locator('.cm-content').fill(sampleQuery);
  await page.locator('button.toolbar-btn--primary').click();
  await page.locator('.results-grid, .grid-container, table, [role="grid"]').first().waitFor();
  await snap(1000);

  // 4: Open Table Data Grid & Perform Inline Cell Edit
  await page.locator('.sidebar__entity-name', { hasText: 'orders' }).click();
  await page.locator('.table-view').waitFor();
  await page.waitForTimeout(400);
  const cell = page.locator('.table-view .grid-cell').filter({ hasText: 'processing' }).first();
  if (await cell.count()) {
    await cell.dblclick();
    await page.locator('#cell-editor-value').fill('shipped');
    await page.getByRole('button', { name: 'Set value' }).click();
    await page.waitForTimeout(300);
  }
  await snap(1000);

  // 5: Switch to Table Structure & Schema DDL View
  await page.locator('.table-view .toggle-btn', { hasText: 'Structure' }).click();
  await page.locator('.structure-view').waitFor();
  await snap(1000);

  // 6: Open Interactive ERD Visualizer
  await page.locator('.sidebar__erd-btn').waitFor({ state: 'visible' });
  await page.locator('.sidebar__erd-btn').click();
  await page.locator('.erd-canvas, .erd-toolbar').first().waitFor();
  await snap(1000);

  // 7: Open Command Palette
  await page.locator('.title-btn--palette').click();
  await page.locator('.cp-panel').waitFor();
  await snap(700);
  await page.keyboard.press('Escape');

  // 8: Switch to Dark Theme
  await page.getByRole('button', { name: 'Switch to dark theme' }).click();
  await snap(800);

  // 9: Back to Light Theme
  await page.getByRole('button', { name: 'Switch to light theme' }).click();
  await snap(800);

  await context.close();
}

await browser.close();
await server.close();
if (browserConfig) rmSync(browserConfig, { recursive: true, force: true });

console.log('✅ All screenshots and frames captured!');
