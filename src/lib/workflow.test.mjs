import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import ts from 'typescript';
import { compile, compileModule } from 'svelte/compiler';
import { readdirSync } from 'node:fs';

// Use the existing TypeScript dependency so this also runs on Node builds without native TS support.
async function sourceModule(file) {
  const source = readFileSync(new URL(file, import.meta.url), 'utf8');
  return import(moduleUrl(transpile(source)));
}
function transpile(source) {
  return ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2023, module: ts.ModuleKind.ESNext } }).outputText;
}
function moduleUrl(source) {
  return `data:text/javascript;base64,${Buffer.from(source).toString('base64')}`;
}
const { parseCellValue, cellMode, pageWindow, primaryKeySelectors, buildTableChanges,
  normalizeQueryFields, isTaggedValue, formatCellValue, cellWriteRestriction } = await sourceModule('./tableData.ts');
const { encodeTableContent, decodeTableContent } = await sourceModule('./tabPersistence.ts');
const { quoteIdentifier, selectTableSql } = await sourceModule('./sql.ts');
const { SQL_WELCOME_QUERY, defaultQueryContent, isSqlWelcomeQuery } = await sourceModule('./queryDefaults.ts');
const { formatMongoCommand } = await sourceModule('./editorFormatting.ts');
const { savedConnectionConfig, hasConnectionUrl, canExecuteQueries } = await sourceModule('./connectionPolicy.ts');
const { createNativeCloseHandler } = await sourceModule('./nativeClose.ts');
const { formatAsInStatement, formatAsMarkdownTable, formatAsSqlInsert, formatAsTsv, formatAsCsv } = await sourceModule('./clipboardFormats.ts');
const { isDarkTheme, getSavedTheme, AVAILABLE_THEMES, DARK_THEMES, LIGHT_THEMES } = await sourceModule('./themes.ts');

test('MongoDB query tabs start with JSON and replace only the legacy SQL welcome comments', () => {
  const mongoStarter = defaultQueryContent('mongodb');
  assert.deepEqual(JSON.parse(mongoStarter), { find: 'collection_name', filter: {}, limit: 100 });
  assert.equal(defaultQueryContent('postgres'), SQL_WELCOME_QUERY);
  assert.equal(isSqlWelcomeQuery(SQL_WELCOME_QUERY), true);
  assert.equal(isSqlWelcomeQuery(`${SQL_WELCOME_QUERY}\n`), false);
  assert.equal(isSqlWelcomeQuery('{"find":"users","filter":{}}'), false);
});

test('MongoDB editor formatting pretty-prints JSON commands and rejects invalid JSON', () => {
  assert.equal(
    formatMongoCommand('{"insertOne":"orders","document":{"active":true,"count":3}}'),
    '{\n  "insertOne": "orders",\n  "document": {\n    "active": true,\n    "count": 3\n  }\n}'
  );
  assert.throws(() => formatMongoCommand('-- not JSON'));
});

const fields = [{ name: 'id', data_type: 'INTEGER' }, { name: 'value', data_type: 'TEXT' }];
const rows = [[1, 'first'], [2, 'second']];

test('pagination uses a sentinel row instead of treating the returned row count as a total', () => {
  assert.deepEqual(pageWindow([1, 2, 3], 2), { rows: [1, 2], hasMore: true });
  assert.deepEqual(pageWindow([1, 2], 2), { rows: [1, 2], hasMore: false });
  assert.deepEqual(pageWindow([], 2), { rows: [], hasMore: false });
});

test('cell values distinguish empty text, literal NULL, SQL NULL, and omitted defaults', () => {
  assert.equal(parseCellValue('', 'text'), '');
  assert.equal(parseCellValue('NULL', 'text'), 'NULL');
  assert.equal(parseCellValue('', 'null'), null);
  assert.equal(parseCellValue('', 'default'), undefined);
  assert.equal(parseCellValue('42', 'number', 'INTEGER'), 42);
  assert.equal(parseCellValue('false', 'boolean'), false);
  assert.deepEqual(parseCellValue('{"active":true}', 'json'), { active: true });
});

test('invalid or unsafe numbers are not silently coerced', () => {
  for (const input of ['', 'abc', 'Infinity', '0x10', '9007199254740993']) {
    assert.throws(() => parseCellValue(input, 'number'));
  }
  assert.throws(() => parseCellValue('1.5', 'number', 'INTEGER'));
  assert.throws(() => parseCellValue('yes', 'boolean'));
  assert.throws(() => parseCellValue('{broken}', 'json'));
});

test('SQLite runtime storage types take precedence over affinity', () => {
  assert.equal(cellMode('not a number', 'INTEGER'), 'text');
  assert.equal(cellMode(1, 'INTEGER'), 'number');
  assert.equal(cellMode(null, 'TEXT'), 'null');
  assert.equal(cellMode(undefined, 'INTEGER'), 'default');
});

test('SQLite editing preserves REAL values in INTEGER columns and TEXT values in BOOLEAN columns', () => {
  const realMode = cellMode(1.5, 'INTEGER', 'sqlite');
  assert.equal(realMode, 'number');
  assert.equal(parseCellValue('1.5', realMode, 'INTEGER', 'sqlite'), 1.5);
  assert.deepEqual(primaryKeySelectors(fields, [1.5, 'real key'], ['id']), [{ column: 'id', value: 1.5 }]);
  for (const invalid of [Infinity, NaN, Number.MAX_SAFE_INTEGER + 1]) {
    assert.throws(() => primaryKeySelectors(fields, [invalid, 'invalid key'], ['id']), /unsafe/);
  }
  for (const text of ['false', 'true', '0', '1', '']) {
    const mode = cellMode(text, 'BOOLEAN', 'sqlite');
    assert.equal(mode, 'text');
    assert.equal(parseCellValue(text, mode, 'BOOLEAN', 'sqlite'), text);
  }
  assert.equal(cellMode(0, 'BOOLEAN', 'sqlite'), 'number');
  assert.equal(cellMode(true, 'BOOLEAN', 'sqlite'), 'boolean');
  assert.equal(cellMode('false', 'BOOLEAN', 'postgres'), 'boolean');
  assert.throws(() => parseCellValue('1.5', 'number', 'INTEGER', 'postgres'), /requires an integer/);
  const dynamicFields = [{ name: 'id', data_type: 'INTEGER' }, { name: 'real', data_type: 'INTEGER' }, { name: 'flag', data_type: 'BOOLEAN' }];
  const changes = buildTableChanges('items', undefined, dynamicFields, [[1, 1.5, 'false']], ['id'], { '0,1': 2.5, '0,2': 'true' }, [], [{ real: 1.5, flag: 'false' }]);
  assert.deepEqual(changes.updates.map(update => update.value), [2.5, 'true']);
  assert.deepEqual(changes.inserts[0].data, [{ real: 1.5, flag: 'false' }]);
});

test('tagged BLOB keys never collide with TEXT keys containing the same hex', () => {
  const dynamicFields = [{ name: 'key', data_type: null }, { name: 'value', data_type: 'TEXT' }];
  const blob = { $kanos_type: 'blob', hex: '61' };
  const dynamicRows = [['61', 'text'], [blob, 'blob']];
  assert.equal(isTaggedValue('61'), false);
  assert.equal(isTaggedValue(blob), true);
  assert.equal(formatCellValue('61'), '61');
  assert.equal(formatCellValue(blob), "BLOB x'61' (1 byte)");
  assert.equal(formatCellValue({ $kanos_type: 'blob', hex: '' }), "BLOB x'' (0 bytes)");
  assert.deepEqual(primaryKeySelectors(dynamicFields, dynamicRows[0], ['key']), [{ column: 'key', value: '61' }]);
  assert.throws(() => primaryKeySelectors(dynamicFields, dynamicRows[1], ['key']), /tagged/);
  const safe = buildTableChanges('items', undefined, dynamicFields, dynamicRows, ['key'], { '0,1': 'changed' }, [0], []);
  assert.equal(safe.deletes[0].primary_keys[0].value, '61');
  assert.throws(() => buildTableChanges('items', undefined, dynamicFields, dynamicRows, ['key'], { '1,1': 'changed' }, [], []), /tagged/);
  assert.throws(() => buildTableChanges('items', undefined, dynamicFields, dynamicRows, ['key'], {}, [1], []), /tagged/);
  assert.equal(formatCellValue(JSON.stringify(blob)), JSON.stringify(blob));
  assert.equal(isTaggedValue(JSON.stringify(blob)), false);
});

test('MongoDB ObjectId selectors stay distinct from same-shaped string ids', () => {
  const mongoFields = [{ name: '_id', data_type: 'mixed' }, { name: 'value', data_type: 'mixed' }];
  const objectId = { $oid: '507f1f77bcf86cd799439011' };
  const objectIdRow = [objectId, 'before'];

  assert.deepEqual(
    primaryKeySelectors(mongoFields, objectIdRow, ['_id'], 'mongodb'),
    [{ column: '_id', value: objectId }]
  );
  assert.throws(() => primaryKeySelectors(mongoFields, objectIdRow, ['_id']), /tagged/);
  assert.deepEqual(
    primaryKeySelectors(mongoFields, ['507f1f77bcf86cd799439011', 'before'], ['_id'], 'mongodb'),
    [{ column: '_id', value: '507f1f77bcf86cd799439011' }]
  );
  assert.deepEqual(
    primaryKeySelectors(mongoFields, [{ $numberLong: '9007199254740993' }, 'before'], ['_id'], 'mongodb'),
    [{ column: '_id', value: { $numberLong: '9007199254740993' } }]
  );

  const changes = buildTableChanges(
    'items', undefined, mongoFields, [objectIdRow], ['_id'], { '0,1': 'after' }, [], [], 'mongodb'
  );
  assert.deepEqual(changes.updates[0].primary_keys, [{ column: '_id', value: objectId }]);
});

test('unsafe i64 tags retain exact digits, lock cells and selectors, and reject forged writes', () => {
  for (const digits of ['9007199254740992', '9223372036854775807', '-9223372036854775808']) {
    const tagged = { $kanos_type: 'integer', value: digits };
    assert.equal(formatCellValue(tagged), `INTEGER ${digits} (exact)`);
    assert.match(cellWriteRestriction(fields[1], tagged), /Tagged cells/);
    assert.throws(() => primaryKeySelectors(fields, [tagged, 'x'], ['id']), /tagged/);
    assert.throws(() => buildTableChanges('items', undefined, fields, [[1, tagged]], ['id'], { '0,1': 'replacement' }, [], []), /Tagged cells/);
    assert.throws(() => buildTableChanges('items', undefined, fields, rows, ['id'], { '0,1': tagged }, [], []), /Tagged cells/);
    assert.throws(() => buildTableChanges('items', undefined, fields, rows, ['id'], {}, [], [{ value: tagged }]), /Tagged cells/);
    assert.throws(() => parseCellValue(JSON.stringify(tagged), 'json', '', 'sqlite'), /Tagged cells/);
  }
  assert.throws(() => parseCellValue('9223372036854775807', 'number', 'INTEGER', 'sqlite'), /safe precision/);
  assert.throws(() => buildTableChanges('items', undefined, fields, rows, ['id'], { '0,1': Number.MAX_SAFE_INTEGER + 1 }, [], []), /Unsafe numeric/);
});

test('generated and binary columns are locked for both existing and new rows', () => {
  const rawFields = [...fields, { name: 'computed', data_type: null }, { name: 'payload', data_type: null }];
  const metadata = [{ column_name: 'computed', data_type: 'INTEGER', generated: true }, { column_name: 'payload', data_type: 'BLOB', generated: false }];
  const normalized = normalizeQueryFields(rawFields, metadata);
  assert.equal(normalized[2].generated, true);
  assert.equal(normalized[2].data_type, 'INTEGER');
  assert.equal(normalized[0].generated, false);
  assert.equal(normalizeQueryFields([{ name: 'computed', data_type: null, generated: true }], [])[0].generated, true);
  const existing = [[1, 'text', 2, { $kanos_type: 'blob', hex: '61' }]];
  for (const [index, name, message] of [[2, 'computed', /Generated/], [3, 'payload', /Binary/]]) {
    assert.match(cellWriteRestriction(normalized[index], existing[0][index]), message);
    assert.match(cellWriteRestriction(normalized[index], undefined), message);
    assert.throws(() => buildTableChanges('items', undefined, normalized, existing, ['id'], { [`0,${index}`]: 'override' }, [], []), message);
    assert.throws(() => buildTableChanges('items', undefined, normalized, existing, ['id'], {}, [], [{ [name]: null }]), message);
  }
  const changes = buildTableChanges('items', undefined, normalized, existing, ['id'], { '0,1': 'safe' }, [], [{ value: 'inserted' }]);
  assert.equal(changes.updates[0].value, 'safe');
  assert.deepEqual(changes.inserts[0].data, [{ value: 'inserted' }]);
});

test('tagged values in untyped cells and unknown reserved tags fail closed', () => {
  for (const tagged of [{ $kanos_type: 'blob', hex: '61' }, { $kanos_type: 'blob', hex: 'bad' }, { $kanos_type: 'future' }, { $kanos_type: null }]) {
    assert.equal(isTaggedValue(tagged), true);
    assert.match(cellWriteRestriction(fields[1], tagged), /Tagged cells/);
    assert.throws(() => buildTableChanges('items', undefined, fields, [[1, tagged]], ['id'], { '0,1': 'text' }, [], []), /Tagged cells/);
    assert.throws(() => buildTableChanges('items', undefined, fields, rows, ['id'], {}, [], [{ value: tagged }]), /Tagged cells/);
  }
});

test('changes preserve typed values, explicit NULL inserts, and original primary keys', () => {
  const changes = buildTableChanges('items', undefined, fields, rows, ['id'], { '0,1': 12 }, [1], [{ value: null }]);
  assert.equal(changes.updates[0].value, 12);
  assert.deepEqual(changes.updates[0].primary_keys, [{ column: 'id', value: 1 }]);
  assert.deepEqual(changes.deletes[0].primary_keys, [{ column: 'id', value: 2 }]);
  assert.deepEqual(changes.inserts[0].data, [{ value: null }]);
});

test('deleted rows do not also receive pending updates', () => {
  const changes = buildTableChanges('items', 'main', fields, rows, ['id'], { '0,1': 'changed' }, [0], []);
  assert.equal(changes.updates.length, 0);
  assert.equal(changes.deletes.length, 1);
});

test('row mutations require safe, complete primary keys and reject key edits', () => {
  assert.throws(() => primaryKeySelectors(fields, rows[0], []));
  assert.throws(() => primaryKeySelectors(fields, [null, 'x'], ['id']));
  assert.throws(() => primaryKeySelectors(fields, [Number.MAX_SAFE_INTEGER + 1, 'x'], ['id']));
  assert.throws(() => primaryKeySelectors(fields, rows[0], ['missing']));
  assert.throws(() => buildTableChanges('items', undefined, fields, rows, ['id'], { '0,0': 9 }, [], []));
  assert.throws(() => buildTableChanges('items', undefined, fields, rows, ['id'], {}, [], [{}]));
});

test('table tab metadata survives restoration without using the display title as identity', () => {
  const encoded = encodeTableContent('odd."table', 'my.schema');
  assert.deepEqual(decodeTableContent(encoded, 'Renamed tab'), { tableName: 'odd."table', schemaName: 'my.schema' });
  assert.deepEqual(decodeTableContent(null, 'legacy_table'), { tableName: 'legacy_table' });
  assert.deepEqual(decodeTableContent('{broken}', 'legacy_table'), { tableName: 'legacy_table' });
  assert.deepEqual(decodeTableContent('{"version":1,"tableName":9}', 'legacy_table'), { tableName: 'legacy_table' });
});

test('SQL generation quotes identifiers and respects dialect limit syntax', () => {
  assert.equal(quoteIdentifier('a"b'), '"a""b"');
  assert.equal(quoteIdentifier('a`b', 'mysql'), '`a``b`');
  assert.equal(quoteIdentifier('a]b', 'sql_server'), '[a]]b]');
  assert.equal(selectTableSql('items', 'main', 'sqlite', 100), 'SELECT * FROM "main"."items" LIMIT 100;');
  assert.equal(selectTableSql('items', 'dbo', 'sql_server', 100), 'SELECT TOP 100 * FROM [dbo].[items];');
});

async function storeModule(file, invoke, confirm = async () => true) {
  const key = `kanos_test_${Math.random()}`;
  globalThis[key] = { invoke, confirm };
  const mocks = moduleUrl(`export const invoke = globalThis[${JSON.stringify(key)}].invoke; export const confirm = globalThis[${JSON.stringify(key)}].confirm;`);
  const source = transpile(readFileSync(new URL(file, import.meta.url), 'utf8'));
  let code = compileModule(source, { filename: file, generate: 'client' }).js.code;
  code = code.replace(/(['"])svelte\/internal\/client\1/g, JSON.stringify(import.meta.resolve('svelte/internal/client')));
  code = code.replace(/(['"])@tauri-apps\/(api\/core|plugin-dialog)\1/g, JSON.stringify(mocks));
  const metadata = moduleUrl(transpile(readFileSync(new URL('./tabPersistence.ts', import.meta.url), 'utf8')));
  code = code.replace(/(['"])\.\.\/tabPersistence\1/g, JSON.stringify(metadata));
  const policy = moduleUrl(transpile(readFileSync(new URL('./connectionPolicy.ts', import.meta.url), 'utf8')));
  code = code.replace(/(['"])\.\.\/connectionPolicy\1/g, JSON.stringify(policy));
  return import(moduleUrl(code));
}

const config = { connection_type: 'sqlite', host: ':memory:', name: 'Test', socket_path_enabled: false, read_only_mode: false, trust_server_certificate: false };

test('saved IDs remain stable across sessions and failed disconnects retain the active workspace', async () => {
  let nextSession = 0;
  let disconnectFails = true;
  const store = await storeModule('./stores/connection.svelte.ts', async command => {
    if (command === 'save_connection') return 'saved-id';
    if (command === 'list_connections') return [];
    if (command === 'connect') return `session-${++nextSession}`;
    if (command === 'disconnect' && disconnectFails) throw new Error('disconnect failed');
  });
  const saved = { ...config };
  await store.saveConnection(saved);
  assert.equal(saved.id, 'saved-id');
  await store.connect(saved);
  assert.equal(store.connection.sessionId, 'session-1');
  assert.equal(store.connection.savedConnectionId, 'saved-id');
  await assert.rejects(store.connect(saved));
  await assert.rejects(store.disconnect());
  assert.equal(store.connection.sessionId, 'session-1');
  disconnectFails = false;
  await store.disconnect();
  await store.connect(saved);
  assert.equal(store.connection.sessionId, 'session-2');
  assert.equal(store.connection.savedConnectionId, 'saved-id');
});

test('saving redacts every credential without removing active-session secrets', async () => {
  const secret = { ...config, password: 'database-secret', ssh: {
    password: 'ssh-secret', passphrase: 'key-secret', bastion_password: 'bastion-secret',
    bastion_passphrase: 'bastion-key-secret', host: 'jump.example', private_key: '/key',
  } };
  const persisted = savedConnectionConfig(secret);
  assert.equal(persisted.password, undefined);
  for (const field of ['password', 'passphrase', 'bastion_password', 'bastion_passphrase']) assert.equal(persisted.ssh[field], undefined);
  assert.equal(persisted.ssh.private_key, '/key');
  assert.equal(secret.ssh.passphrase, 'key-secret');
  let savedPayload;
  const store = await storeModule('./stores/connection.svelte.ts', async (command, args) => {
    if (command === 'save_connection') { savedPayload = args.config; return 'saved-id'; }
    if (command === 'list_connections') return [];
    if (command === 'connect') return 'session-id';
  });
  await store.saveConnection(secret);
  await store.connect(secret);
  assert.equal(savedPayload.password, undefined);
  assert.equal(savedPayload.ssh.bastion_passphrase, undefined);
  assert.equal(store.connection.activeConfig.password, 'database-secret');
  assert.equal(store.connection.activeConfig.ssh.bastion_passphrase, 'bastion-key-secret');
});

test('URL connections connect unsaved even with a name and previous saved ID', async () => {
  const url = { ...config, id: 'old-saved-id', name: 'Named URL', connection_type: 'mongodb', connection_url: 'mongodb://user:password@localhost/db' };
  assert.equal(hasConnectionUrl(url), true);
  assert.throws(() => savedConnectionConfig(url), /cannot be saved/);
  let connected;
  const commands = [];
  const store = await storeModule('./stores/connection.svelte.ts', async (command, args) => {
    commands.push(command);
    connected = args.config;
    return 'url-session';
  });
  await assert.rejects(store.saveConnection(url), /cannot be saved/);
  await store.connect(url);
  assert.deepEqual(commands, ['connect']);
  assert.equal(connected.id, undefined);
  assert.equal(store.connection.savedConnectionId, null);
  assert.equal(store.connection.activeConfig.connection_url, url.connection_url);
  assert.equal(url.id, 'old-saved-id');
});

test('read-only query policy allows SQLite but rejects every remote engine', () => {
  assert.equal(canExecuteQueries('sqlite', true), true);
  for (const engine of ['postgres', 'mysql', 'mariadb', 'sql_server', 'mongodb', 'redis', 'generic']) {
    assert.equal(canExecuteQueries(engine, true), false);
    assert.equal(canExecuteQueries(engine, false), true);
  }
});

test('native close prevents default and flushes persistence before destroying', async () => {
  const calls = [];
  let leaving = false;
  const handler = createNativeCloseHandler({
    isLeaving: () => leaving, setLeaving: value => { leaving = value; },
    canLeave: async () => { calls.push('confirm'); return true; },
    flush: async () => { calls.push('flush'); },
    destroy: async () => { calls.push('destroy'); },
    onError: error => { throw error; }, onBlocked: () => {},
  });
  await handler({ preventDefault: () => { calls.push('prevent'); } });
  assert.deepEqual(calls, ['prevent', 'confirm', 'flush', 'destroy']);
  assert.equal(leaving, false);
});

test('native close respects cancellation, failures, and concurrent leave operations', async () => {
  let leaving = false;
  let allowed = false;
  let flushFails = false;
  let destroyed = false;
  const errors = [];
  const handler = createNativeCloseHandler({
    isLeaving: () => leaving, setLeaving: value => { leaving = value; },
    canLeave: async () => allowed,
    flush: async () => { if (flushFails) throw new Error('flush failed'); },
    destroy: async () => { destroyed = true; },
    onError: error => errors.push(error), onBlocked: () => {},
  });
  await handler({ preventDefault() {} });
  assert.equal(destroyed, false);
  allowed = true;
  leaving = true;
  await handler({ preventDefault() {} });
  assert.equal(destroyed, false);
  leaving = false;
  flushFails = true;
  await handler({ preventDefault() {} });
  assert.equal(destroyed, false);
  assert.match(errors[0].message, /flush failed/);
  assert.equal(leaving, false);
});

test('tab persistence saves SQL and table identity under saved IDs and normalizes active flags', async () => {
  const persisted = new Map();
  let allowClose = false;
  const store = await storeModule('./stores/tabs.svelte.ts', async (command, args) => {
    if (command === 'upsert_tab') persisted.set(args.tab.id, structuredClone(args.tab));
    if (command === 'delete_tab') persisted.delete(args.id);
    if (command === 'list_tabs') return [...persisted.values()].filter(tab => tab.connection_id === args.connectionId);
  }, async () => allowClose);
  const query = store.addQueryTab('SELECT 1', 'saved-id');
  store.updateTabContent(query, 'SELECT 2');
  const table = store.addTableTab('items', 'main', 'saved-id');
  await store.flushTabPersistence();
  assert.equal(persisted.get(query).content, 'SELECT 2');
  assert.equal(persisted.get(query).connection_id, 'saved-id');
  assert.equal(persisted.get(query).is_active, false);
  assert.equal(persisted.get(table).is_active, true);
  assert.ok(persisted.get(query).created_at < 100000000000);
  store.clearTabs();
  await store.loadPersistedTabs('saved-id');
  assert.equal(store.activeTab().tableName, 'items');
  assert.equal(store.activeTab().schemaName, 'main');
  store.setTabDirty(table, true);
  await store.closeTab(table);
  assert.equal(store.tabState.tabs.length, 2);
  allowClose = true;
  store.setTabBusy(table, true);
  await store.closeTab(table);
  assert.equal(store.tabState.tabs.length, 2);
  store.setTabBusy(table, false);
  await store.closeTab(table);
  await store.flushTabPersistence();
  assert.equal(store.tabState.tabs.length, 1);
  assert.equal(persisted.has(table), false);
  store.clearTabs();
  await store.loadPersistedTabs('other-saved-id');
  assert.equal(store.tabState.tabs.length, 0);
});

test('history records success and failure with saved IDs and second-based timestamps', async () => {
  const entries = [];
  const store = await storeModule('./stores/history.svelte.ts', async (command, args) => {
    assert.equal(command, 'add_history_entry');
    entries.push(args.entry);
    return 'history-id';
  });
  await store.recordHistory('saved-id', 'SELECT 1', 10);
  await store.recordHistory(undefined, 'broken SQL', 2, 'syntax error');
  assert.equal(entries[0].connection_id, 'saved-id');
  assert.equal(entries[0].had_error, false);
  assert.ok(Math.abs(entries[0].executed_at - Date.now() / 1000) < 2);
  assert.equal(entries[1].connection_id, null);
  assert.equal(entries[1].had_error, true);
  assert.equal(entries[1].error_msg, 'syntax error');
  assert.equal(store.historyState.revision, 2);
});

test('schema refreshes ignore obsolete sessions and expose errors', async () => {
  let release;
  const stale = new Promise(resolve => { release = resolve; });
  const store = await storeModule('./stores/schema.svelte.ts', async (command, args) => {
    if (args.sessionId === 'old') await stale;
    if (args.sessionId === 'broken') throw new Error('schema failed');
    if (command === 'list_tables') return [{ name: args.sessionId, entity_type: 'table' }];
    return [];
  });
  const oldLoad = store.loadSchema('old');
  await store.loadSchema('new');
  release();
  await oldLoad;
  assert.equal(store.schemaState.tables[0].name, 'new');
  await store.loadSchema('broken');
  assert.match(store.schemaState.error, /schema failed/);
  assert.equal(store.schemaState.isLoading, false);
  store.clearSchema();
  assert.equal(store.schemaState.tables.length, 0);
});

test('clipboard formats generate SQL IN clauses, GFM markdown, SQL inserts, and delimited data', () => {
  assert.equal(formatAsInStatement([]), '()');
  assert.equal(formatAsInStatement([1, 2, 3]), '(1, 2, 3)');
  assert.equal(formatAsInStatement(['apple', "it's fresh", null]), "('apple', 'it''s fresh', NULL)");

  const headers = ['id', 'name', 'active'];
  const testRows = [
    [1, 'Alice', true],
    [2, "Bob O'Reilly", false],
  ];

  const md = formatAsMarkdownTable(headers, testRows);
  assert.equal(
    md,
    '| id | name | active |\n| --- | --- | --- |\n| 1 | Alice | true |\n| 2 | Bob O\'Reilly | false |'
  );

  const insertPostgres = formatAsSqlInsert('users', headers, testRows[1], 'public', 'postgres');
  assert.equal(
    insertPostgres,
    'INSERT INTO "public"."users" ("id", "name", "active") VALUES (2, \'Bob O\'\'Reilly\', FALSE);'
  );

  const insertMysql = formatAsSqlInsert('users', ['id', 'name'], [1, 'Alice'], null, 'mysql');
  assert.equal(
    insertMysql,
    'INSERT INTO `users` (`id`, `name`) VALUES (1, \'Alice\');'
  );

  const tsv = formatAsTsv([[1, 'Alice\tSmith'], [2, 'Bob']], ['id', 'name']);
  assert.equal(tsv, 'id\tname\n1\t"Alice\tSmith"\n2\tBob');

  const csv = formatAsCsv([[1, 'Alice,Smith'], [2, 'Bob']], ['id', 'name']);
  assert.equal(csv, 'id,name\n1,"Alice,Smith"\n2,Bob');
});

test('theme utilities classify palettes accurately and fallback to light mode', () => {
  assert.equal(isDarkTheme('light'), false);
  assert.equal(isDarkTheme('kanos-light'), false);
  assert.equal(isDarkTheme('one-light'), false);
  assert.equal(isDarkTheme('vscode-light'), false);
  assert.equal(isDarkTheme('dark'), true);
  assert.equal(isDarkTheme('kanos-dark'), true);
  assert.equal(isDarkTheme('one-dark'), true);
  assert.equal(isDarkTheme('dracula'), true);
  assert.equal(isDarkTheme('nord'), true);
  assert.equal(isDarkTheme('github-dark'), true);

  assert.equal(AVAILABLE_THEMES.length, DARK_THEMES.length + LIGHT_THEMES.length);
  for (const t of AVAILABLE_THEMES) {
    assert.ok(t.id && t.name && t.category && t.accentPreview && t.bgPreview);
  }

  const origLocalStorage = globalThis.localStorage;
  try {
    globalThis.localStorage = {
      getItem: () => null,
      setItem: () => {},
    };
    assert.equal(getSavedTheme(), 'light');

    globalThis.localStorage.getItem = () => 'invalid-corrupt-theme';
    assert.equal(getSavedTheme(), 'light');

    globalThis.localStorage.getItem = () => 'dracula';
    assert.equal(getSavedTheme(), 'dracula');
  } finally {
    globalThis.localStorage = origLocalStorage;
  }
});

test('SQL identifier quoting handles quotes, special symbols, and dialect variations', () => {
  assert.equal(quoteIdentifier('table', 'mysql'), '`table`');
  assert.equal(quoteIdentifier('my`table', 'mysql'), '`my``table`');
  assert.equal(quoteIdentifier('table', 'mariadb'), '`table`');

  assert.equal(quoteIdentifier('table', 'sql_server'), '[table]');
  assert.equal(quoteIdentifier('my]table', 'sql_server'), '[my]]table]');

  assert.equal(quoteIdentifier('table', 'postgres'), '"table"');
  assert.equal(quoteIdentifier('my"table', 'postgres'), '"my""table"');
  assert.equal(quoteIdentifier('table', 'sqlite'), '"table"');

  assert.equal(selectTableSql('users', 'dbo', 'sql_server', 100), 'SELECT TOP 100 * FROM [dbo].[users];');
  assert.equal(selectTableSql('users', undefined, 'sql_server'), 'SELECT * FROM [users];');
  assert.equal(selectTableSql('users', 'public', 'postgres', 50), 'SELECT * FROM "public"."users" LIMIT 50;');
  assert.equal(selectTableSql('users', undefined, 'mysql', 25), 'SELECT * FROM `users` LIMIT 25;');
});

test('all Svelte components and rune stores compile', () => {
  function walk(directory) {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const file = new URL(entry.name, directory);
      if (entry.isDirectory()) walk(new URL(`${entry.name}/`, directory));
      else if (file.pathname.endsWith('.svelte')) compile(readFileSync(file, 'utf8'), { filename: file.pathname, generate: 'client' });
      else if (file.pathname.endsWith('.svelte.ts')) compileModule(transpile(readFileSync(file, 'utf8')), { filename: file.pathname, generate: 'client' });
    }
  }
  walk(new URL('../', import.meta.url));
});
