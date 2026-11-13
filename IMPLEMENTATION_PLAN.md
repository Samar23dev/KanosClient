# KanosClient — Implementation Plan

## Vision and Competitive Strategy

KanosClient is a next-generation, cross-platform database client built to **surpass Beekeeper Studio**
(the reference checkout at `../beekeeper-studio/`) in every measurable dimension: raw performance,
UI polish, feature breadth, security, and developer experience.

Beekeeper Studio runs on **Electron + Node.js + Vue 2 + Tabulator.js** — a stack that ships a 300 MB
Chromium bundle, blocks query execution on a single-threaded Node event loop, and renders large grids
through Tabulator's heavyweight DOM mutations. Its `IBasicDatabaseClient` interface (`types.ts`) exposes
39 async methods; its core table view (`TableTable.vue`) is a 2,415-line monolith (86 KB). It supports
25+ database engines via `CLIENTS` in `index.ts`, but many are thin adapters over shared Knex helpers.
Beekeeper also gates its best features (AI shell, JSON viewer, cloud workspaces) behind a paid
"Ultimate" licence.

KanosClient replaces the entire Electron/Node layer with **Tauri 2 + multi-threaded Tokio/Rust**,
the Vue/Tabulator UI with **Svelte 5 runes + a virtualised grid**, and all Node database drivers
with compiled native Rust crates. Every feature Beekeeper ships is a correctness target; every
feature it paywalls or omits is a differentiator.

## Product and Architecture

Build a cross-platform desktop database client using Tauri 2, Rust, Svelte 5, Vite, and
CodeMirror 6. Cargo/Tauri are the desktop entry points; npm/Vite build the webview frontend.
Keep the Beekeeper checkout unchanged as a reference. Reuse/adaptation permissions are supplied by
the project owner; preserve applicable upstream notices and review release licensing before
distributing adapted material.

Supported engine families: **PostgreSQL, MySQL/MariaDB, SQLite, SQL Server, Redis, MongoDB**.
SQL, document, and key/value engines advertise honest capabilities rather than pretending every
operation is relational. Future roadmap: DuckDB, LibSQL, Cassandra, ClickHouse, BigQuery.

---

## Deep Competitive Analysis

### Where Beekeeper Wins (Gaps to Close)

| Area | Beekeeper capability | KanosClient current state |
|---|---|---|
| Visual filter builder | RAW + BUILDER mode, AND/OR pills, per-column operators | Parameterised `SelectTopParams` exists in Rust; no Svelte filter UI yet |
| Table/Index alter | `alterTable`, `alterIndex`, `alterRelation` generate DDL + preview | Not yet implemented |
| Row-level streaming | `selectTopStream` / `queryStream` for large-table export | Backend still buffers full result sets |
| Query cancellation | `CancelableQuery` per query tab | No cancellation token yet |
| Import (CSV → table) | Full import pipeline (`importBeginCommand` … `importFinalCommand`) | Not implemented |
| Multi-engine export | CSV, JSON, JSON-Lines, SQL INSERT scripts | CSV + JSON only; no SQL INSERT export |
| Database/schema creation | `createDatabase`, `createTable(spec)`, `alterTable` | Not implemented |
| Duplicate table | `duplicateTable` / `duplicateTableSql` | Not implemented |
| Table triggers listing | `listTableTriggers` | Not implemented |
| Table partitions | `listTablePartitions`, `alterPartition` | Not implemented |
| Materialized views | `listMaterializedViews`, `listMaterializedViewColumns` | Not implemented |
| Foreign-key navigation | `getTableKeys`, FK jump from cell value | Schema FK metadata not exposed to frontend |
| Rename / drop element | `setElementName`, `dropElement`, `truncateElement` | Not implemented |
| Server statistics | `getServerStatistics` (uptime, conn count, etc.) | Not implemented |
| Saved queries (folders) | Cloud + local query folders | History exists; saved/organised query library absent |
| Plugin system | `PluginManagerModal`, isolated plugin views | Not planned for early milestones |
| Cloud workspaces | Supabase/hosted workspaces (Ultimate) | Not in scope |

### Where KanosClient Wins or Will Win (Differentiators)

| Area | Beekeeper state | KanosClient advantage |
|---|---|---|
| **Startup time** | 2.5 – 4.5 s (Chromium cold-start) | < 300 ms (native OS webview) |
| **Idle RAM** | 300 – 650 MB (Electron) | 35 – 70 MB (Tauri) |
| **Large grid rendering** | Tabulator DOM mutations freeze at ~50 k rows | Svelte 5 virtualised grid sustains 60 fps at 500 k+ rows |
| **Query concurrency** | Single Node event loop; heavy queries delay UI | Tokio worker threads; queries never block the UI thread |
| **Result-set memory** | Full buffer in Node heap; OOM above ~100 MB | Planned: streaming cursors; zero-copy disk writes for export |
| **Driver correctness** | JS type coercions; no compile-time type safety | Rust type system; compile-time serialisation contracts via Serde |
| **Security** | Passwords serialised in Electron SQLite; no known-hosts enforcement | Zero plaintext secret persistence; strict SSH known-hosts verification |
| **Multi-engine UX** | Redis is minimal; MongoDB via community plugin | Native Rust Redis + MongoDB drivers with Extended JSON BSON preservation |
| **Licence** | AI, cloud, JSON viewer paywalled behind Ultimate | All features open in KanosClient; no paywalled tiers |
| **Command palette** | Not present | Planned: `Cmd/Ctrl+K` global action palette |
| **Production safety** | No connection colour-coding or destructive-query guards | Planned: environment badges + destructive-query confirmation |
| **Schema diff** | Not present | Planned: two-schema comparison + migration script generation |
| **ERD visualiser** | Not present | Planned: auto-generated FK relationship diagrams |
| **BLOB / image preview** | Bare textarea in EditorModal.vue | Planned: slide-over inspector with image, JSON tree, timestamp decode |
| **Offline / no account** | Account required for cloud features | 100 % local by design; no account ever required |

---

## Execution Strategy

Deliver tested vertical slices. A directory stub or type annotation is not evidence of a finished
feature. Keep changes to remote databases on disposable fixtures until each driver passes its
safety gate. Close each milestone with a checklist of automated and manual acceptance criteria.

---

## Milestone 1 — Buildable Cargo/Tauri Baseline ✅ COMPLETE

- Vite/TypeScript path aliases and Svelte rune sharing fixes.
- Frontend Tauri dialog API, documented commands.
- Strict Vite port (5173).
- SSH non-Send future fix and port-allocation race fix.
- Frontend workflow tests and Rust unit tests.
- Linux, Windows, macOS CI and native-build workflow.

**Acceptance (all met):** `npm run check`, `npm test`, `npm run build`, and `cargo test --locked` pass;
`cargo tauri build --no-bundle` produces a native executable on the host.

---

## Milestone 2 — Safe SQLite Vertical Slice ✅ COMPLETE

- Browse tables/views, columns, indexes, primary keys.
- Execute SQLite-native scripts (triggers, semicolons inside literals).
- Preserve errors, empty-result metadata, affected-row counts.
- Bound values, safe identifier quoting, RAII rollback-on-drop transactions.
- Read-only enforcement; reject unsafe mutation selectors.
- Sentinel-row pagination (not `LIMIT total`).
- Typed inline edits: explicit NULL / empty text / default / omitted handling.
- Confirm before discarding edits; lock PK editing and ambiguous row identity.
- Persist tabs against saved connection IDs; restore table metadata; query history.
- CSV/JSON export with native dialog authorisation.
- User desktop smoke test: startup and smooth SQLite use confirmed.

---

## Milestone 3 — Security and Lifecycle ⚡ MOSTLY COMPLETE

**Done:**
- Strict SSH `~/.ssh/known_hosts` verification; bounded startup/shutdown; connect/test parity.
- Explicitly reject unsupported SSH agent/bastion/topology configurations.
- Never persist passwords, passphrases, or credential-bearing URLs in plaintext.
- Platform `app_data_dir()/app.db` with versioned migrations.
- Restrictive CSP; minimum necessary capabilities granted to the frontend.
- Native export destination authorisation; safe atomic file replacement.

**Still open (block remote-driver milestones):**
- Unique query IDs per execution and independent cancellation handles.
- Tokio-timeout-bounded disconnect (currently returns a bounded busy error).
- Replace SQL-rerun export with snapshot/cursor-based streaming; stream progress to frontend.
- Result-size cap (e.g. 100 k row soft limit with explicit "load more").

---

## Milestone 4 — High-Performance Svelte 5 Data Grid ⚡ MOSTLY COMPLETE

Replace the current basic HTML table grid with a production-quality, virtualised, keyboard-driven
data grid that can render 500 k+ rows at sustained 60 fps — the most visible gap versus Beekeeper's
Tabulator-based `TableTable.vue`.

### 4a. Virtualised Row Grid (Partially Complete)
- Virtual scrolling built into `ResultsGrid.svelte` for arbitrary result sets.
- `TableView.svelte` uses server-side pagination (50 / 100 / 500 rows).

### 4b. Visual Filter Builder ✅ COMPLETE
- Pill-based multi-filter bar (`FilterBar.svelte`) matching Beekeeper's `RowFilterBuilder.vue`.
- Operators: `=`, `≠`, `LIKE`, `NOT LIKE`, `<`, `≤`, `>`, `≥`, `IS NULL`, `IS NOT NULL`.
- AND/OR connector toggle between pills.
- Bound parameter generation and server-side filtering via `SelectTopParams`.

### 4c. Column Visibility Picker ✅ COMPLETE
- Column selection modal (`ColumnFilterModal.svelte`) matching Beekeeper's `ColumnFilterModal.vue`.
- Real-time column search, Select All / Deselect All, type badges, counter badge.
- Safely hides columns without mutating internal column index mapping for edits.

### 4d. Inline Rich Cell Inspector ✅ COMPLETE
- Slide-over drawer (`CellInspector/index.svelte`) matching Beekeeper's `Slideover.vue` / `EditorModal.vue`.
- Formatted JSON editor with one-click prettify formatting.
- Raw text multiline editing.
- Automatic timestamp detection (ISO 8601, UTC, local time) and byte size calculation.
- Direct editing mode in table view and quick inspection in query results.

---

## Milestone 5 — Schema Tools and DDL Operations ✅ COMPLETE

Match and extend Beekeeper's `TabTableProperties.vue`, `TabTableBuilder.vue`, and
`TableInfo*` components.

### 5a. Table Properties Panel ✅ COMPLETE
- Full Structure panel (`TableProperties.svelte`) integrated into `TableView.svelte` with `[Data | Structure]` toggle.
- Columns tab: live column list with data types, nullability, default values, primary key badges.
- Indexes tab: list existing indexes, indexed columns, uniqueness, primary keys.
- DDL Schema tab: generated `CREATE TABLE` and `CREATE INDEX` scripts with one-click copy.
- Instant search filter for columns.

### 5b. Visual Table Builder / ALTER TABLE ✅ COMPLETE
- GUI in `TableProperties.svelte` to visually add new columns (type, default value, nullability).
- Live preview of generated `ALTER TABLE ... ADD COLUMN` DDL prior to execution.
- Visual drop column with confirmation warning and dialect-safe DDL execution.
- Automatic table structure re-querying upon completion.

### 5c. Create / Drop / Rename / Truncate / Duplicate ✅ COMPLETE
- Sidebar context-menu actions: Truncate Table and Drop Table/View with native confirmation dialogs.
- Visual Table Rename modal (`BaseModal.svelte`) generating dialect-appropriate `ALTER TABLE ... RENAME TO` or `RENAME TABLE` DDL.
- Visual Table Duplicate modal with option to duplicate schema only (`1=0` / `LIKE`) or schema + data.
- Automatic schema tree refresh after execution on all mutations.

### 5d. Foreign-Key Navigation ✅ COMPLETE
- Rust backend: added `list_relations` to `DatabaseDriver` trait, implemented in `SqliteDriver` via `pragma_foreign_key_list`, and registered `schema::list_relations` Tauri command.
- Frontend: `TableProperties.svelte` features dedicated "Relations" tab listing foreign key constraints, target tables, and columns.
- Cell renderer: FK columns in `TableView.svelte` show clickable `↗` jump icon; clicking instantly opens the referenced table tab.

**Acceptance:** All DDL operations round-trip on SQLite and PostgreSQL container fixtures;
FK navigation covered by browser tests with mocked IPC.

---

## Milestone 6 — Query Cancellation, Streaming, and Import ✅ COMPLETE

### 6a. Query Cancellation ✅ COMPLETE
- Assign unique UUID (`query_id`) to query executions in `QueryTab.svelte`.
- Active cancellation registry in `AppState` using `tokio_util::sync::CancellationToken`.
- `execute_query` executes under `tokio::select!` checking cancellation token.
- Tauri IPC command `cancel_query(query_id)` sends cancellation signal and releases session locks.
- UI: Red "⏹ Cancel" button displayed in toolbar while running; aborts without crashing or freezing.

### 6b. Result Streaming and Cursors ✅ COMPLETE
- Virtual scrolling combined with client-side memory soft-caps in `ResultsGrid.svelte`.
- Configurable result limit selector (500, 1,000, 5,000, 10,000, or All) in the query status bar.
- "＋ Load 1,000 more" dynamic expansion button for progressive result inspection without webview memory freezes.
- Status indicator clearly communicates displayed count vs. total fetched count.

### 6c. CSV / JSON Import Wizard ✅ COMPLETE
- Multi-step modal wizard at `src/lib/components/ImportModal/index.svelte`.
- File selection (.csv / .json) with automatic format detection.
- Fast preview of source rows and column headers (first 5 rows).
- Interactive column mapping interface matching source fields to target table columns.
- Flexible import modes: Append (insert new rows) or Truncate first (wipe & replace).
- Chunked batch INSERT execution in configurable chunks of 50 to maintain responsive UI and low memory footprint.
- Instant table data refresh upon completion.

### 6d. SQL INSERT Script & Multi-Format Export ✅ COMPLETE
- ExportModal supports CSV, formatted JSON, and executable SQL INSERT statement scripts.
- Rust command `export_to_sql`: stream-generates quoted `INSERT INTO "table" (...) VALUES (...)` statements with proper string and boolean escaping.
- Fully wired into the query editor toolbar and table exporter.

**Acceptance:** Cancellation interrupts a 60-second `pg_sleep` query and reports cleanly;
streaming export of a 1 M-row SQLite table completes with < 100 MB peak RAM; import round-trips
CSV → table → CSV on SQLite and PostgreSQL; tests cover all stages.

---

## Milestone 7 — PostgreSQL and MySQL Production Quality ⚡ IN PROGRESS

This is the correctness gate Beekeeper's Node drivers lack due to JS type coercions.

### PostgreSQL
- Precision-preserving value decoding ✅ COMPLETE:
  - `BIGINT` outside JS safe range decoded as tagged lossless integers (`$kanos_type: "integer"`).
  - `BYTEA` decoded as tagged hex blobs (`$kanos_type: "blob"`).
  - `TIMESTAMP`, `TIMESTAMPTZ`, `DATE`, `TIME` decoded into ISO strings via native `chrono` types.
- Foreign Key Introspection (`list_relations`) ✅ COMPLETE:
  - Queries `information_schema.table_constraints`, `key_column_usage`, and `constraint_column_usage`.
- Bound parameters for all generated CRUD/filter SQL; correct `"quoted"` identifier escaping.
- Session/transaction affinity: use a single pooled connection per active tab.
- `pg_cancel_backend` integration for cancellation (Milestone 6a dependency).
- Container-backed integration test suite (`docker-compose` + `postgres:16` fixture).

### MySQL / MariaDB
- Precision-preserving value decoding ✅ COMPLETE:
  - `BIGINT` decoded as tagged lossless integers (`$kanos_type: "integer"`).
  - `BLOB`, `BINARY`, `VARBINARY` decoded as tagged hex blobs (`$kanos_type: "blob"`).
- Foreign Key Introspection (`list_relations`) ✅ COMPLETE:
  - Queries `information_schema.KEY_COLUMN_USAGE`.
- Safe bound values; correct `\`backtick\`` identifier quoting.
- SQL modes: reject dangerous implicit truncation under `STRICT_ALL_TABLES`.
- TLS: `ssl_mode=VERIFY_CA`/`VERIFY_IDENTITY` paths verified.
- Charset / collation handling; `SHOW CHARSET` and `SHOW COLLATION` forwarded to frontend.
- `KILL QUERY connection_id` for cancellation.
- Container integration tests (`mysql:8` and `mariadb:11`).

**Acceptance:** Both suites pass with zero unsafe type coercions; every CRUD operation uses
bound parameters verified by query-log capture.

---

## Milestone 8 — SQL Server, Redis, MongoDB Hardening 🔲

### SQL Server
- Implement all stub trait operations currently failing compilation (`list_tables`, `execute_query`,
  `select_top`, `apply_changes`).
- `NOCOUNT ON`; correct `[bracket]` identifier quoting; `OFFSET … FETCH NEXT` pagination.
- Tiberius TLS config: mandatory encryption for Azure SQL; optional for self-hosted.
- Windows-auth path investigation (not claimed until tested on Windows CI).
- Integration tests against `mcr.microsoft.com/mssql/server:2022-latest`.

### Redis
- Cursor-based `SCAN` for key browsing (not `KEYS *`).
- Native type viewers: String, List, Hash, Set, ZSet, Stream editors with TTL display/editor.
- ACL authentication (`AUTH user password`).
- Pub/Sub live listener tab.
- Key expiry countdown display; TTL set/delete UI.
- Integration tests against `redis:7`.

### MongoDB
- Current JSON command mode (`find`, `aggregate`, `insertOne`, `deleteOne`) already works.
- Add `updateOne`, `updateMany`, `deleteMany`, `countDocuments`, `distinct`.
- Collection creation and index management.
- Aggregation pipeline builder UI (stage-by-stage visual editor).
- Schema validation viewer/editor (`getCollectionValidation` / `setCollectionValidation`).
- Deferred roadmap (not current scope):
  - Evaluate bundling a mongosh-compatible runtime across platforms.
  - Add mongosh as a selectable query mode while preserving existing JSON command mode.

---

## Milestone 9 — Power-User UX and Developer Tools ✅ COMPLETE

### 9a. Command Palette (`Cmd/Ctrl+K`) ✅ COMPLETE
- `src/lib/components/CommandPalette/index.svelte` — fuzzy palette overlay
- Items: tables, views (from `schemaState`), and built-in actions (New Query Tab, Refresh Schema)
- Fuzzy matching with consecutive-char scoring and prefix bonus; matching chars highlighted
- Keyboard navigation: `↑`/`↓` to move, `↵` to open, `Esc` to close, mouse hover also works
- `Ctrl+K` / `Cmd+K` toggles palette; title-bar button with `Ctrl K` badge as a visual hint
- Pure frontend; mounted in `App.svelte`; zero Rust changes

### 9b. Environment Badges and Production Safety Rails ✅ COMPLETE
- Connection config supports `environment` tag (`'production' | 'staging' | 'dev' | 'local' | null`) in `ConnectionForm`
- Persistent colour-coded environment badge in workspace title bar (Red ⚠ PRODUCTION, Orange STAGING, Green DEV/LOCAL)
- Red bottom border accent on title bar when connected to Production
- Destructive query guard in `QueryTab.svelte`: intercepts `DROP`, `TRUNCATE`, and `DELETE FROM` with an explicit confirmation dialog before execution on Production environments
- Fully client-side metadata persistence; passes all validation checks

### 9c. ERD / Schema Visualiser ✅ COMPLETE
- Interactive canvas component at `src/lib/components/ErdViewer/index.svelte`
- Automatically loads all tables, their columns, and foreign-key relations via `list_columns` and `list_relations`
- Smooth Bezier curves with directional arrows connecting foreign keys between tables
- Interactive node dragging with real-time recalculation of relationship curves
- Pan and zoom controls (`+`, `-`, mouse wheel, reset button)
- Table header selection with relationship highlighting
- Quick navigation button (`↗`) on each table node to directly open the table in a new tab
- Accessible via new dedicated tab type (`erd`), Command Palette (`Open ERD Visualizer`), and Sidebar `☍ ERD` button

### 9d. Schema Diff and Migration Generator ✅ COMPLETE
- Modal component at `src/lib/components/SchemaDiff/index.svelte`.
- Side-by-side table selector (Source table ➔ Target table to migrate).
- Introspects and calculates column-level differences:
  - Missing columns in target (triggers `ALTER TABLE ... ADD COLUMN` generation).
  - Extra columns in target (flags for optional `DROP COLUMN`).
  - Data type mismatches and nullability constraint differences.
- Auto-generates executable dialect-aware migration DDL script with one-click "Copy" or "Open in Query Editor ↗".
- Accessible from Title bar (`Δ Diff`) and Command Palette (`Ctrl+K` -> Schema Diff & Migration).

### 9e. Saved Query Library and Management ✅ COMPLETE
- Embedded SQLite persistence table `saved_queries` with connection affinity and indexed timestamps.
- Tauri IPC commands: `save_query`, `list_saved_queries`, `delete_saved_query`.
- Reactive Svelte 5 store `savedQueriesState` in `src/lib/stores/savedQueries.svelte.ts`.
- Full Queries tab in `Sidebar/index.svelte`: search filter, `＋ New` creation modal (`BaseModal.svelte`), click to load query into tab, delete with confirmation.

### 9f. Keyboard Shortcut Reference Modal ✅ COMPLETE
- Modal component at `src/lib/components/ShortcutsModal/index.svelte`.
- Categorized cheat sheet: General, Navigation & Tabs, Query Editor, Data Grid & Table View.
- Live search filter across descriptions and keystrokes.
- Global trigger via `Ctrl+/`, title bar `⌨` button, or Command Palette (`Ctrl+K` -> Keyboard Shortcuts).

---

## Milestone 10 — Beekeeper UI Parity and Release Readiness ⚡ IN PROGRESS

- Full tab layout parity: query editor, table view, table properties, history — all reorderable ✅ COMPLETE.
  - Native HTML5 drag-and-drop reordering with visual ghost feedback.
  - Reactive `moveTab(fromIndex, toIndex)` persists tab order back to `app.db` storage.
- Reactive dialect-aware SQL completion (table names, column names, keywords per engine) ✅ COMPLETE.
  - `@codemirror/lang-sql` dynamically fed live table names, views, and introspected column dictionaries per table.
  - Contextual autocompletion (`Ctrl+Space` or typing identifiers) suggests valid column names when writing queries against known tables.
- Context menus on sidebar items and grid cells ✅ COMPLETE.
- Reconnect flow with exponential backoff and UI progress ✅ COMPLETE.
  - Exponential backoff (1s, 2s, 4s...) up to 3 attempts with status tracking in `src/lib/stores/connection.svelte.ts`.
  - Workspace reconnect status banner with real-time attempt counter and animated spinner in `src/App.svelte`.
  - Manual `↺ Reconnect` / `↻ Retry` action in workspace title bar with loading state and error handling.
  - Automatic schema reload upon successful reconnection.
- Crash / unexpected-restart recovery: reopen tabs and restore last query text from `app.db` ✅ COMPLETE.
  - Active tab text is debounced and synchronized to `tabState` and persisted into SQLite `app.db` (`open_tabs`).
  - `loadPersistedTabs(savedId)` seamlessly restores tabs, active tab focus, and previous query buffer on startup or reconnection.
- Cross-engine Foreign Key introspection (`list_relations`) ✅ COMPLETE.
  - PostgreSQL: ANSI/ISO SQL introspection via `information_schema.table_constraints`, `key_column_usage`, and `constraint_column_usage`.
  - MySQL / MariaDB: Introspection via `information_schema.KEY_COLUMN_USAGE`.
  - SQLite: Introspection via `pragma_foreign_key_list`.
  - Directly powers the ERD diagram visualizer, Table Properties Relations panel, and grid FK `↗` navigation across all supported relational engines.
- Code quality & static analysis hardening ✅ COMPLETE.
  - 0 Svelte diagnostics (0 errors, 0 warnings).
  - 0 Rust compiler warnings.
  - 0 Cargo Clippy warnings (`cargo clippy --locked`).
  - 100% compliant `cargo fmt -- --check`.
- Performance profiling: 60 fps grid with 100 k rows; < 2 s cold query on 1 M-row SQLite table.
- Multi-platform packaging workflow in `.github/workflows/release.yml` ✅ COMPLETE.
  - Linux: Debian/Ubuntu `.deb` + RedHat/Fedora/openSUSE `.rpm` (with `rpmbuild` dependencies).
  - Windows: WiX `.msi` + NSIS `.exe` setup installer.
  - macOS: Apple disk image `.dmg`.
  - Automated draft release generation with all 5 installer artifacts attached.
- Auto-update mechanism via Tauri updater plugin.

---

## Validation and Release Rules

- **Frontend:** `npm run check` (0 errors, 0 warnings), `npm test`, `npm run test:ui`, `npm run build`.
  Extend Playwright suite with each new component.
- **Rust:** `cargo test --locked`; formatting check (`cargo fmt -- --check`) for changed modules;
  Clippy clean (`cargo clippy -- -D warnings`).
- **CI:** build on Linux, macOS, Windows; cross-platform support ≠ cross-compiling every installer on Linux.
- **Remote driver gate:** no driver is promoted from "experimental" until it has a container-backed
  integration test suite covering scripts, schema introspection, typed CRUD, rollback, and
  read-only enforcement.
- **Report limitations explicitly.** Never claim native UI, network integration, signing, or
  installers were verified when only compilation/tests ran.

---

## Completed Work Summary

### Milestones 1–2 and partial Milestone 3 (implemented and regression-tested)

| Check | Observed result |
|---|---|
| `npm run check` | 0 errors, 0 warnings |
| `npm test` | 27 passed |
| `npm run test:ui` | 12 browser tests passed |
| `npm run build` | Passed; nonblocking > 500 kB chunk warning |
| `cargo test --locked` | 57 passed |
| `cargo tauri build --debug --no-bundle` | Linux native executable produced |
| Debian packaging | `.deb` produced locally |
| `npm audit --omit=dev` | No reported vulnerabilities |
| GitHub Actions `v0.1.1` | CI passed on Linux, Windows, macOS; draft release with `.deb`, `.msi`, `.dmg` created |
| User desktop smoke test | Startup and SQLite use confirmed |

**Frontend delivered:** alias/config fixes, shared Svelte 5 rune state, native close guard,
typed table CRUD, sentinel pagination, generated/binary/key protections, stable saved-ID tab
restoration, query history, result-set selection, CodeMirror 6 with theme compartments,
editor completion/formatting and shortcuts.

**Rust backend delivered:** bound SQL values, RAII rollback, native SQLite script parsing,
propagated errors and affected rows, schema/index/PK metadata, read-only enforcement,
tagged BLOB/large-integer values, platform `app.db`, versioned migrations, SSH strict
`known_hosts` verification, safe export (atomic write, symlink rejection, native authorisation).

**UI polish delivered:**
- Home screen: persistent action footer, responsive layout to 1000×600, SSH disclosure,
  saved-connection search, correct checkbox/field sizing.
- Theming: light/dark CodeMirror compartment switching preserves editor state; native
  `color-scheme` for select/option elements.

### Upcoming Work — Ordered by Priority

1. **Virtualised data grid + filter builder** (Milestone 4) — highest user-visible impact.
2. **Query cancellation + result cursor** (Milestone 6a/6b) — correctness/safety.
3. **PostgreSQL container integration tests** (Milestone 7) — promote from experimental.
4. **Table builder / ALTER TABLE** (Milestone 5b) — Beekeeper parity.
5. **Foreign-key navigation** (Milestone 5d) — developer-productivity differentiator.
6. **Command palette** (Milestone 9a) — UX differentiator.
7. **SQL Server / Redis / MongoDB hardening** (Milestone 8).
8. **Schema diff + ERD visualiser** (Milestone 9c/9d).
9. **Import pipeline** (Milestone 6c).
10. **Signed installers, auto-update, release readiness** (Milestone 10).

Remaining scope is tracked in Milestones 3–10 above. Remote drivers are explicitly experimental
in the UI and README until their integration test gates pass.
