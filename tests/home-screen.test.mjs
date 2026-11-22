import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { createServer } from 'vite';

const root = fileURLToPath(new URL('../', import.meta.url));
const screenshots = new URL('../test-artifacts/', import.meta.url);
let server;
let browser;
let baseUrl;
let browserConfig;

before(async () => {
  server = await createServer({ root, server: { port: 0, strictPort: false, host: '127.0.0.1' } });
  await server.listen();
  const address = server.httpServer.address();
  baseUrl = `http://127.0.0.1:${address.port}`;
  const executablePath = process.env.KANOS_BROWSER_PATH || (existsSync('/usr/bin/google-chrome') ? '/usr/bin/google-chrome' : undefined);
  // Tests use synthetic credentials/data, in a disposable headless browser profile.
  browserConfig = mkdtempSync(join(tmpdir(), 'kanos-browser-config-'));
  browser = await chromium.launch({ executablePath, headless: true,
    env: { ...process.env, XDG_CONFIG_HOME: browserConfig }, args: ['--no-sandbox', '--disable-dev-shm-usage'] });
  mkdirSync(screenshots, { recursive: true });
}, { timeout: 60000 });

after(async () => {
  await browser?.close();
  await server?.close();
  if (browserConfig) rmSync(browserConfig, { recursive: true, force: true });
});

async function home(viewport = { width: 1514, height: 840 }, theme = 'light') {
  const context = await browser.newContext({ viewport });
  const page = await context.newPage();
  page.setDefaultTimeout(6000);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.addInitScript(({ theme }) => {
    if (theme) localStorage.setItem('kanos-theme', theme);
    const saved = [{ id: 'saved-sqlite', name: 'Local SQLite', config_json: JSON.stringify({
      id: 'saved-sqlite', name: 'Local SQLite', connection_type: 'sqlite', host: '/home/developer/data/sample.db',
      socket_path_enabled: false, read_only_mode: false, trust_server_certificate: false,
    }), created_at: 1, updated_at: 1 }];
    window.isTauri = true;
    window.__testCalls = [];
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
      unregisterListener: () => {},
    };
    let callbackId = 0;
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      transformCallback: () => ++callbackId,
      unregisterCallback: () => {},
      invoke: async (command, args) => {
        window.__testCalls.push({ command, args });
        if (command === 'list_connections') return saved;
        if (command === 'test_connection') {
          await new Promise(resolve => setTimeout(resolve, 500));
          return { version_string: 'SQLite test fixture', connection_type: 'sqlite', default_schema: 'main' };
        }
        if (command === 'connect') return 'test-session';
        if (command === 'list_tables') return [{ name: 'tasks', schema: 'main', entity_type: 'table' }];
        if (command === 'list_databases') return ['main'];
        if (command === 'get_primary_keys') return ['id'];
        if (command === 'list_columns') return [
          { column_name: 'id', data_type: 'INTEGER', nullable: false, generated: false, has_default: false, ordinal_position: 0 },
          { column_name: 'title', data_type: 'TEXT', nullable: true, generated: false, has_default: false, ordinal_position: 1 },
        ];
        if (command === 'select_top') return {
          fields: [{ name: 'id', data_type: 'INTEGER' }, { name: 'title', data_type: 'TEXT' }],
          rows: [[1, 'Theme regression fixture']], row_count: 1, execution_time_ms: 1,
        };
        if (command === 'execute_query') {
          const rowCount = 200;
          const colCount = 15;
          const fields = Array.from({ length: colCount }, (_, ci) => ({ name: `col_${ci + 1}`, data_type: 'TEXT' }));
          const rows = Array.from({ length: rowCount }, (_, i) =>
            Array.from({ length: colCount }, (_, ci) => `Row ${i + 1} Col ${ci + 1} Long Value Description`)
          );
          return [{
            fields,
            rows,
            row_count: rowCount,
            execution_time_ms: 5
          }];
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
  try {
    await page.getByRole('button', { name: 'Local SQLite', exact: false }).waitFor();
  } catch (error) {
    const content = await page.locator('body').innerText();
    await context.close();
    throw new Error(`Home did not mount: ${errors.join('; ')}\n${content.slice(0, 1800)}`, { cause: error });
  }
  return { page, context, errors };
}

test('new installs open in light mode by default', async () => {
  const { page, context } = await home({ width: 1280, height: 720 }, null);
  try {
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme), 'light');
    await page.getByRole('button', { name: 'Switch to dark theme' }).waitFor();
  } finally {
    await context.close();
  }
});

async function choose(page, name) {
  await page.getByRole('group', { name: 'Database type' }).getByRole('button', { name, exact: true }).click();
}

for (const viewport of [{ width: 1514, height: 840 }, { width: 1280, height: 720 }, { width: 1000, height: 600 }]) {
  for (const theme of ['light', 'dark']) {
    test(`home fits ${viewport.width}x${viewport.height} in ${theme} theme, including expanded SSH`, async () => {
      const { page, context, errors } = await home(viewport, theme);
      try {
        if (viewport.height >= 840) {
          const option = await page.locator('.option-row').boundingBox();
          const footer = await page.locator('.action-footer').boundingBox();
          assert.ok(option.y + option.height <= footer.y, `initial read-only option fits above the footer: ${JSON.stringify({ option, footer })}`);
        }
        await page.screenshot({ path: fileURLToPath(new URL(`home-${theme}-${viewport.width}.png`, screenshots)) });
        await page.getByRole('button', { name: /SSH tunnel/ }).click();
        const geometry = await page.evaluate(() => {
          const rect = selector => {
            const box = document.querySelector(selector).getBoundingClientRect();
            return { top: box.top, right: box.right, bottom: box.bottom, width: box.width };
          };
          return { viewport: { width: innerWidth, height: innerHeight }, documentWidth: document.documentElement.scrollWidth,
            home: rect('.connection-page'), footer: rect('.action-footer'), checkbox: rect('#read-only'),
            option: rect('.option-row'), actions: [...document.querySelectorAll('.conn-actions button')].map(button => {
              const box = button.getBoundingClientRect(); return { right: box.right, bottom: box.bottom, top: box.top };
            }), scrollable: document.querySelector('.conn-scroll').scrollHeight > document.querySelector('.conn-scroll').clientHeight };
        });
        assert.ok(geometry.documentWidth <= viewport.width, 'no document horizontal overflow');
        assert.ok(geometry.home.bottom <= viewport.height + 1, 'home fits below the shell header');
        assert.ok(geometry.footer.bottom <= viewport.height + 1, 'footer remains visible');
        assert.ok(geometry.checkbox.width <= 20, 'checkbox does not receive text-input width');
        assert.ok(geometry.option.right <= viewport.width, 'option description stays within the form');
        for (const action of geometry.actions) {
          assert.ok(action.right <= viewport.width && action.bottom <= viewport.height + 1 && action.top >= 0, 'all actions stay in the viewport');
        }
        assert.ok(geometry.scrollable, 'expanded content scrolls independently of the footer');
        await page.screenshot({ path: fileURLToPath(new URL(`home-${theme}-${viewport.width}-ssh.png`, screenshots)) });
        assert.deepEqual(errors, []);
      } finally { await context.close(); }
    });
  }
}

test('saved search/selection and New connection clear the form without leaking old credentials', async () => {
  const { page, context, errors } = await home();
  try {
    await page.getByLabel('Search saved connections').fill('not-present');
    await page.getByText('No matching connections', { exact: true }).waitFor();
    await page.getByLabel('Search saved connections').fill('SQLite');
    await page.getByRole('button', { name: /Local SQLite/ }).click();
    assert.equal(await page.getByLabel('Database file path', { exact: true }).inputValue(), '/home/developer/data/sample.db');
    await page.getByLabel('Read-only workspace', { exact: true }).check();
    await page.getByRole('button', { name: '+ New connection', exact: true }).click();
    assert.equal(await page.getByLabel('Database file path', { exact: true }).inputValue(), '');
    assert.equal(await page.getByLabel('Read-only workspace', { exact: true }).isChecked(), false);
    await choose(page, 'PostgreSQL');
    await page.getByLabel('Password', { exact: true }).fill('temporary-test-secret');
    await page.getByRole('button', { name: '+ New connection', exact: true }).click();
    assert.equal(await page.getByLabel('Password', { exact: true }).inputValue(), '');
    assert.equal(await page.getByLabel('Host', { exact: true }).inputValue(), 'localhost');
    assert.equal(await page.getByLabel('Port', { exact: true }).inputValue(), '5432');
    assert.deepEqual(errors, []);
  } finally { await context.close(); }
});

test('connection test locks fields and keeps feedback/actions visible', async () => {
  const { page, context, errors } = await home({ width: 1000, height: 600 });
  try {
    await choose(page, 'SQLite');
    await page.getByLabel('Database file path', { exact: true }).fill(':memory:');
    await page.getByRole('button', { name: 'Test connection', exact: true }).click();
    assert.equal(await page.getByLabel('Database file path', { exact: true }).isDisabled(), true);
    assert.equal(await page.getByRole('button', { name: 'Connect', exact: true }).isDisabled(), true);
    await page.getByText('✓ Connected: SQLite test fixture', { exact: true }).waitFor();
    assert.equal(await page.getByLabel('Database file path', { exact: true }).isDisabled(), false);
    const resultBox = await page.getByText('✓ Connected: SQLite test fixture', { exact: true }).boundingBox();
    assert.ok(resultBox.y + resultBox.height <= 600);
    assert.deepEqual(errors, []);
  } finally { await context.close(); }
});

for (const initialTheme of ['light', 'dark']) {
  test(`workspace controls and SQL editor follow ${initialTheme} theme and live switching`, async () => {
    const { page, context, errors } = await home(undefined, initialTheme);
    try {
      await choose(page, 'SQLite');
      await page.getByLabel('Database file path', { exact: true }).fill(':memory:');
      await page.getByRole('button', { name: 'Connect', exact: true }).click();
      const content = page.locator('.cm-content');
      await content.waitFor();
      const sql = "SELECT id, 'hello', 42 FROM tasks; -- theme test";
      await content.fill(sql);
      await content.press('End');
      // Separate the next typing event into its own undo group.
      await page.waitForTimeout(600);
      await page.keyboard.insertText(' extra');
      await content.press('Shift+ArrowLeft');
      await page.evaluate(() => { window.__editorNode = document.querySelector('.cm-editor'); });

      async function checkTheme(theme) {
        const expected = theme === 'light' ? 'rgb(255, 255, 255)' : 'rgb(26, 27, 35)';
        await page.waitForFunction(expected => getComputedStyle(document.querySelector('.cm-editor')).backgroundColor === expected, expected);
        const colors = await page.evaluate(() => {
          const editor = document.querySelector('.cm-editor');
          const color = selector => getComputedStyle(document.querySelector(selector)).color;
          const token = text => [...document.querySelectorAll('.cm-line span')].find(span => span.textContent === text);
          return { scheme: getComputedStyle(editor).colorScheme,
            text: color('.cm-content'), gutter: getComputedStyle(document.querySelector('.cm-gutters')).backgroundColor,
            keyword: getComputedStyle(token('SELECT')).color, string: getComputedStyle(token("'hello'")).color,
            comment: getComputedStyle(token('-- theme test extra')).color };
        });
        assert.equal(colors.scheme, theme);

        assert.notEqual(colors.keyword, colors.text);
        assert.notEqual(colors.string, colors.keyword);
        assert.notEqual(colors.comment, colors.text);
        assert.notEqual(colors.gutter, expected);
        await page.screenshot({ path: fileURLToPath(new URL(`workspace-editor-${theme}.png`, screenshots)) });
      }
      await checkTheme(initialTheme);
      const nextTheme = initialTheme === 'light' ? 'dark' : 'light';
      await page.getByRole('button', { name: `Switch to ${nextTheme} theme` }).click();
      await checkTheme(nextTheme);
      assert.equal(await page.evaluate(() => window.__editorNode === document.querySelector('.cm-editor')), true, 'editor is not recreated');
      assert.equal(await content.innerText(), sql + ' extra');
      await content.focus();
      assert.equal(await page.evaluate(() => window.getSelection().toString()), 'a', 'selection survives theme switching');
      await content.press('ControlOrMeta+z');
      assert.equal(await content.innerText(), sql, 'undo history survives theme switching');

      await page.locator('.sidebar__entity-name', { hasText: 'tasks' }).click();
      const select = page.getByRole('combobox', { name: 'Rows per page' });
      await select.waitFor();
      for (const theme of [nextTheme, initialTheme]) {
        if (theme === initialTheme) await page.getByRole('button', { name: `Switch to ${theme} theme` }).click();
        const styles = await select.evaluate(element => {
          const control = getComputedStyle(element), option = getComputedStyle(element.options[0]);
          return { scheme: control.colorScheme, color: control.color, background: control.backgroundColor,
            optionColor: option.color, optionBackground: option.backgroundColor };
        });
        assert.equal(styles.scheme, theme);
        assert.equal(styles.background, theme === 'light' ? 'rgb(255, 255, 255)' : 'rgb(34, 36, 46)');
        assert.equal(styles.color, theme === 'light' ? 'rgb(26, 27, 35)' : 'rgb(226, 228, 239)');
        assert.equal(styles.optionColor, styles.color);
        assert.equal(styles.optionBackground, styles.background);
        await page.screenshot({ path: fileURLToPath(new URL(`workspace-table-${theme}.png`, screenshots)) });
      }
      await select.selectOption('500');
      await page.waitForFunction(() => window.__testCalls.some(call => call.command === 'select_top' && call.args.params.limit === 501));
      assert.equal(await select.inputValue(), '500');
      await page.locator('.tab-bar [role="tab"]').first().click();
      assert.equal(await content.innerText(), sql);
      assert.deepEqual(errors, []);
    } finally { await context.close(); }
  });
}

test('Enter submits the selected connection once', async () => {
  const { page, context } = await home();
  try {
    await choose(page, 'SQLite');
    await page.getByLabel('Database file path', { exact: true }).fill(':memory:');
    await page.getByLabel('Database file path', { exact: true }).press('Enter');
    await page.waitForFunction(() => window.__testCalls.some(call => call.command === 'connect'));
    const calls = await page.evaluate(() => window.__testCalls.filter(call => call.command === 'connect'));
    assert.equal(calls.length, 1);
    assert.equal(calls[0].args.config.host, ':memory:');
    assert.equal(calls[0].args.config.connection_type, 'sqlite');
  } finally { await context.close(); }
});

test('top bar gestures, dragging and window controls invoke native window commands', async () => {
  const { page, context, errors } = await home();
  try {
    const splashHeader = page.locator('.splash-header');
    await splashHeader.waitFor();

    // Single click on empty header area -> starts dragging
    await splashHeader.click({ position: { x: 450, y: 19 } });
    await page.waitForFunction(() => window.__testCalls.some(call => call.command === 'plugin:window|start_dragging'));

    // Double click on empty header area -> toggles maximize
    await splashHeader.dblclick({ position: { x: 450, y: 19 } });
    await page.waitForFunction(() => window.__testCalls.some(call => call.command === 'plugin:window|toggle_maximize'));

    // Click on interactive controls (theme switch) does NOT invoke start_dragging
    const dragCountBefore = await page.evaluate(() => window.__testCalls.filter(call => call.command === 'plugin:window|start_dragging').length);
    await page.getByRole('button', { name: 'Switch to dark theme' }).click();
    const dragCountAfter = await page.evaluate(() => window.__testCalls.filter(call => call.command === 'plugin:window|start_dragging').length);
    assert.equal(dragCountAfter, dragCountBefore, 'interactive button click does not initiate window drag');

    // Window controls: Minimize & Maximize buttons
    await page.getByRole('button', { name: 'Minimize' }).click();
    await page.waitForFunction(() => window.__testCalls.some(call => call.command === 'plugin:window|minimize'));

    await page.getByRole('button', { name: 'Maximize' }).click();
    const maxCalls = await page.evaluate(() => window.__testCalls.filter(call => call.command === 'plugin:window|toggle_maximize').length);
    assert.ok(maxCalls >= 2, 'maximize window control triggers toggle_maximize');

    assert.deepEqual(errors, []);
  } finally { await context.close(); }
});

test('keyboard shortcuts modal opens via shortcut and button and closes on escape', async () => {
  const { page, context, errors } = await home();
  try {
    // Open via button
    await page.getByRole('button', { name: 'Keyboard shortcuts' }).click();
    const modal = page.locator('div[role="dialog"]');
    await modal.waitFor();
    assert.equal(await modal.isVisible(), true);

    // Close via Escape
    await page.keyboard.press('Escape');
    await page.waitForFunction(() => !document.querySelector('div[role="dialog"]'));

    // Open via Ctrl+/ keyboard shortcut
    await page.keyboard.press('Control+/');
    await page.locator('div[role="dialog"]').waitFor();
    assert.equal(await page.locator('div[role="dialog"]').isVisible(), true);

    // Close via close button
    await page.getByRole('button', { name: 'Close modal' }).click();
    await page.waitForFunction(() => !document.querySelector('div[role="dialog"]'));

    assert.deepEqual(errors, []);
  } finally { await context.close(); }
});

test('theme system toggles theme attributes and colors cleanly', async () => {
  const { page, context, errors } = await home();
  try {
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');

    await page.getByRole('button', { name: 'Switch to dark theme' }).click();
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'dark');
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme), 'dark');

    await page.getByRole('button', { name: 'Switch to light theme' }).click();
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
    assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme), 'light');

    assert.deepEqual(errors, []);
  } finally { await context.close(); }
});

test('query results grid virtual scrolling is stable and does not run away', async () => {
  const { page, context, errors } = await home();
  try {
    await choose(page, 'SQLite');
    await page.getByLabel('Database file path', { exact: true }).fill(':memory:');
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    const content = page.locator('.cm-content');
    await content.waitFor();

    await content.fill('SELECT * FROM tasks;');
    await page.getByRole('button', { name: /Run/ }).click();

    const gridBody = page.locator('.grid-body');
    await gridBody.waitFor();

    // Verify initial render
    const initialScrollTop = await gridBody.evaluate(el => el.scrollTop);
    assert.equal(initialScrollTop, 0);

    // Scroll down by 400px
    await gridBody.evaluate(el => {
      el.scrollTop = 400;
      el.dispatchEvent(new Event('scroll'));
    });

    // Wait briefly to verify scroll anchoring or reactive effects do not cause a runaway loop
    await page.waitForTimeout(300);

    const midScrollTop = await gridBody.evaluate(el => el.scrollTop);
    assert.equal(midScrollTop, 400, 'scrollTop remains stable at 400 without runaway cascading');

    // Verify virtual rows translated properly
    const translateY = await page.locator('.grid-content').evaluate(el => {
      const match = el.style.transform.match(/translateY\((\d+)px\)/);
      return match ? parseInt(match[1], 10) : -1;
    });
    assert.ok(translateY > 0 && translateY <= 400, 'virtual grid content translateY correctly reflects scrolled position');

    // Verify header horizontal sync
    await gridBody.evaluate(el => {
      el.scrollLeft = 60;
      el.dispatchEvent(new Event('scroll'));
    });
    const bodyScrollLeft = await gridBody.evaluate(el => el.scrollLeft);
    const headerScrollLeft = await page.locator('.grid-header').evaluate(el => el.scrollLeft);
    assert.equal(bodyScrollLeft, 60, 'grid-body scrollLeft is 60');
    assert.equal(headerScrollLeft, bodyScrollLeft, 'header horizontal scrollLeft matches grid-body scrollLeft');

    assert.deepEqual(errors, []);
  } finally { await context.close(); }
});
