# KanosClient implementation plan

## Product and architecture

Build a cross-platform database desktop client with a Beekeeper-inspired workflow and UI, using Tauri 2, Rust, Svelte 5, Vite, and CodeMirror 6. Cargo/Tauri are the desktop entry points; npm builds the webview frontend. Keep the Beekeeper checkout unchanged as a reference. Reuse/adaptation permissions are supplied by the project owner; preserve applicable upstream notices and review release licensing before distributing adapted material.

Six driver families cover seven database products: PostgreSQL, MySQL/MariaDB, SQLite, SQL Server, Redis, and MongoDB. SQL, document, and key/value engines must advertise honest capabilities rather than pretending every operation is relational.

## Execution strategy

Deliver tested vertical slices. A directory or method stub is not evidence of a finished feature. Keep changes to remote databases on disposable fixtures until each driver passes its safety gate.

### Milestone 1 — Buildable Cargo/Tauri baseline (current)

- Configure matching Vite and TypeScript aliases; correct Svelte rune sharing and component errors.
- Install the frontend Tauri dialog API and provide documented commands.
- Bind Vite to the configured strict port.
- Fix SSH non-Send futures and port allocation race.
- Establish frontend workflow tests and Rust tests.
- Add Linux/Windows/macOS verification and native-build CI.

Acceptance: `npm run check`, `npm test`, `npm run build`, and `cargo test --locked` pass. `cargo tauri build --no-bundle` builds a native executable on the host. Interactive launch and installers require separate verification.

### Milestone 2 — Safe SQLite vertical slice (current)

- Browse tables/views, columns, indexes, and primary keys.
- Execute SQLite-native scripts, including triggers and semicolons inside literals.
- Preserve errors, empty result metadata, and affected-row counts.
- Use bound values, safe identifier quoting, and rollback-on-drop transactions.
- Enforce read-only connections and reject unsafe mutation selectors.
- Paginate with a sentinel row instead of interpreting page length as total count.
- Provide typed inline edits, explicit NULL/default handling, insertion and deletion.
- Confirm before discarding edits; prevent key editing and ambiguous row identity.
- Persist tabs against saved connection IDs, restore table metadata, and record query history.
- Verify CSV/JSON output and native export authorization.

Acceptance: automated driver tests cover scripts, schema, filters, pagination, typed CRUD, rollback, readonly behavior, and failed selectors; frontend tests cover payloads and restoration. Native UI smoke test remains a separate manual gate.

### Milestone 3 — Security and lifecycle (partly concurrent)

- Strict SSH known-host verification, bounded startup/shutdown, and connect/test parity.
- Explicitly reject unsupported SSH agent/bastion/topology configurations.
- Never persist connection passwords/passphrases or credential-bearing URLs in plaintext.
- Use Tauri's platform app-data path and versioned app database migrations.
- Add restrictive CSP and minimum necessary capabilities.
- Require native destination authorization and safe file replacement for exports.
- Add query IDs, independent cancellation handles, timeouts, and bounded disconnect.
- Replace rerun-based result exports with snapshots/cursors; stream large exports with progress.

Acceptance: tests cover secret sanitization, host-key refusal, destination refusal, persistence migrations, lifecycle failures, and cancellation. Do not advertise incomplete security options.

### Milestone 4 — PostgreSQL production-quality workflow

- Correct typed decoding, precision-preserving values, and verified TLS.
- Bound parameters for generated CRUD/filters and correct identifier quoting.
- Robust scripts and session/transaction affinity.
- Driver cancellation and result-size limits/cursors.
- Container-backed integration tests for the same workflow as SQLite.

### Milestone 5 — Remaining database families

1. MySQL/MariaDB: safe bound values, SQL modes, TLS, connection affinity, type decoding.
2. SQL Server: implement trait-backed query/schema/CRUD and pagination rather than stub helpers.
3. Redis: cursor browsing, native types, ACL authentication, explicit overwrite/TTL semantics.
4. MongoDB — current implementation: filtered/sorted/projected collection reads, aggregation, typed table CRUD, a JSON command editor/formatter, and opt-in live-engine workflow tests. The table editor supports multiline nested-document editing with recursive Extended JSON conversion, preserving ObjectIds, dates, Decimal128, binary subtypes, and Int64 values.

   Current query limitation: this is not a mongosh shell. Query execution accepts one JSON command object per run and supports `find`, `aggregate`, `insertOne`, and `deleteOne`; it does not yet support shell expressions, multiple pasted commands, `insertMany`, or MongoDB-aware completions. The user has confirmed that a document edit succeeded in the desktop UI; the polished editor layout still needs a separate visual acceptance check.

   Deferred roadmap (not current functionality):
   - Evaluate running and distributing a mongosh-compatible runtime with Tauri across Linux, Windows, and macOS, including process lifecycle, result/error transport, completions, security policy, and packaging.
   - Add mongosh as a selectable query mode while retaining existing JSON commands for compatibility; do not silently reinterpret saved JSON queries.
   - Add MongoDB-aware shell syntax, prompt/history, and context-aware completions.
   - Build Compass-style collection filtering, document browsing, aggregation-pipeline and index workflows, with live-engine and desktop acceptance coverage.

Each family requires real-engine integration tests and truthful capability gating before release.

### Milestone 6 — Beekeeper-style UI and release readiness

- Match connection manager, schema/history/query panels, tab layout, editor/results split, and theming.
- Complete filter builder, saved queries, routines, tab reordering, context menus, and JSON detail panel.
- Reactive dialect/schema completion, formatting, keyboard accessibility, and platform shortcuts.
- Reconnect flow and crash/restart recovery.
- Profile large grids and long-running queries.
- Native installers, signed releases, Windows certificate signing, and macOS notarization.

## Validation and release rules

- Frontend: typecheck, compiler/workflow tests, production build; add interaction/E2E tests as the harness grows.
- Rust: SQLite and app database unit/integration tests, driver tests, formatting checks for changed modules.
- CI: build on each target OS; cross-platform support is not equivalent to cross-compiling every installer on Linux.
- Report limitations explicitly. Never claim native UI, network integration, signing, or installers were verified when only compilation/tests ran.

## Initial implementation results

Implemented milestones 1 and 2 at the source/automated-regression level, plus high-priority milestone 3 hardening. The user subsequently confirmed that desktop startup works and reported SQLite use working smoothly. This is user-reported smoke feedback, not exhaustive interactive acceptance or production release approval.

- Frontend: alias/config/dependency fixes, valid shared rune state, native close guard, typed table CRUD, sentinel pagination, generated/binary/key protections, stable saved-ID tab restoration, query history, result-set selection, editor completion/formatting and shortcuts.
- SQLite: bound SQL values, RAII rollback, native script parsing, propagated errors and affected rows, schema/index/PK metadata, read-only enforcement, tagged BLOB/large-integer values, and runtime-type regression coverage.
- Persistence: platform app-data directory, versioned migrations, plaintext secret removal, private Unix permissions, atomic dependent deletion and tab activation.
- SSH: retained ephemeral listener, strict known-host verification, bounded readiness/cleanup, connect/test parity, and explicit unsupported-option refusal.
- Exports: native per-invocation authorization, safe destination checks and atomic file publication, correct CSV/JSON serialization and duplicate-column rejection. Results remain buffered and SQL-based export still reruns statements.
- CI: Linux/Windows/macOS workflow added, not executed remotely in this session.
- Workspace startup follow-up: added root npm forwarding scripts and workspace documentation so `cargo tauri dev` / `cargo tauri build` work from both `KanosClient/` and `kanoclient/`. Root-level frontend checks, 24 tests, frontend build, and native debug build were verified.

### Validation actually run

| Check | Observed result |
|---|---|
| `npm run check` | 0 errors, 0 warnings |
| `npm test` | 24 passed |
| `npm run build` | Passed; nonblocking >500 kB chunk warning |
| `cargo test --locked --offline` | 52 passed; existing remote-driver/compiler warnings remain |
| Rust formatting of changed core modules | No diffs |
| `cargo tauri build --debug --no-bundle --ci -- --locked --offline` | Built host Linux executable |
| `cargo tauri build --debug --bundles deb --ci -- --locked --offline` | Native executable built; 120-second timeout during bundling; no .deb archive produced |
| Bounded executable launch with isolated temporary app-data/config directories | Failed before application setup: GTK backend initialization unavailable in this environment |
| `npm audit --omit=dev` | No reported vulnerabilities |
| Full `npm audit` | Two low-severity development-tooling findings via vite-plugin-svelte/deepmerge; no fix available in report |

The terminal integration emits an unrelated `Cannot set tty process group` teardown error even after successful compiler/test output. Automated validation above is based on explicit tool output. Separately, the user confirmed successful desktop startup after the root-command fix and reported SQLite working smoothly; individual edit/export/restart/close scenarios have not yet been independently confirmed. Installers remain unverified.

### Home screen repair — implemented, user accepted

The user supplied a screenshot showing the connection form confined to the left, off-screen checkbox text, prominent development notices, and clipped controls. The root causes were a nested `height: 100vh`, a missing flex `min-height: 0`, and the generic text-input width rule applying to checkboxes.

- Connection screen now fits below the app header; its form body scrolls independently of an always-visible action footer.
- Responsive configuration/help layout uses the available width, with compact notices and expandable privacy/migration details.
- Saved connections have search, selected state, and endpoint/type details. New connection resets credentials and configuration instead of only clearing the name/ID.
- Checkboxes have explicit dimensions and wrapped descriptions; paired fields/paths handle narrow layouts.
- Semantic form submission, busy-state locking, accessible database selection/SSH disclosure, and labeled theme control are preserved/improved.
- Added Playwright-based headless Chromium tests using mocked native commands. Nine browser tests passed across light/dark themes at 1514×840, 1280×720, and 1000×600, including expanded SSH, footer/checkbox bounds, saved search/reset, test feedback/busy state, and Enter submission.
- Screenshots are written to ignored `test-artifacts/`. These are Chromium layout/interaction checks, not live native database/dialog verification. Linux CI is configured to run them; remote CI has not been executed here.

### Workspace theming follow-up — implemented

The user accepted the repaired home screen and reported mismatched table page-size dropdown colors and a dark-only SQL editor.

- Declared native `color-scheme` for both app themes and shared select/option colors, including Rows per page. Native popup selection highlights may still be platform-controlled.
- Replaced the hard-coded One Dark editor dependency with shared CSS-token syntax highlighting and themed backgrounds, gutters, caret, active line, selections, bracket matching, and completion menus.
- App theme changes reconfigure the existing CodeMirror instance through a compartment; text, selection, and undo history remain intact. The workspace theme button now has an accessible action label.
- Extended the mocked-IPC Chromium suite from 9 to 11 tests, covering startup in both themes, live switching, SQL token colors, editor identity/text/selection/undo preservation, table select/option colors, and the 500-row pagination payload. Editor and table screenshots are in ignored `test-artifacts/`.
- Validation: `npm run check` returned 0 errors/warnings; all 24 workflow tests and 11 browser tests passed; production build passed with the existing large-chunk warning. No Rust changes; the Rust suite was not rerun for this frontend-only follow-up. Actual native WebKit/GTK popup rendering remains a desktop acceptance check.

### Next executable work

1. Complete the remaining explicit SQLite acceptance checks on a graphical desktop: typed edits and failed-batch rollback, pagination, export dialogs, reconnect/tab restoration, keyboard shortcuts, and unsaved-change protection on native window close. Basic desktop startup and smooth SQLite use have user confirmation; do not infer that every scenario passed.
2. Finish/verify host installer packaging; execute the new Windows/macOS CI jobs and their platform regressions.
3. Implement backend query cancellation/cursors/result caps and snapshot-based export before scaling result sizes.
4. Harden PostgreSQL with real-engine tests, then MySQL/MariaDB; complete SQL Server and the document/key-value workflows.
5. MongoDB shell/Compass-style work is intentionally deferred. When resumed, begin with a runtime feasibility and packaging spike before adding shell execution; preserve the current JSON command mode during migration.
6. Complete Beekeeper visual/interaction parity after the core workflows have reliable acceptance tests.

Remaining scope is tracked in milestones 3–6 above. Remote drivers are explicitly experimental in the UI and README.
