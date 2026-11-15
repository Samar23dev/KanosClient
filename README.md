# KanosClient

**Cross-platform desktop database client** built with **Tauri 2 + Rust + Svelte 5**, designed
to outperform Beekeeper Studio in performance, features, and security. Cargo/Tauri are the
desktop development and build entry points; Vite builds the webview frontend.

**Status: active development. Version 0.2.3.**
SQLite is production-stabilised. PostgreSQL and MySQL are functional for everyday use but lack
server-side query cancellation and transaction affinity (integration test gates pending).
SQL Server, Redis, and MongoDB drivers exist but have varying feature completeness — see
[IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md).

---

## ⚡ Preview & Showcase

<div align="center">
  <img src="docs/screenshots/demo.gif" alt="KanosClient Interactive Walkthrough Demo" width="92%" style="border-radius: 8px; box-shadow: 0 4px 24px rgba(0,0,0,0.18);" />
  <p><em>Lightning-fast native workflow: connection hub, SQL query execution, live inline table editing, schema structure inspector, interactive ERD visualizer, and command palette</em></p>
</div>

<br/>

### 📊 Table Data Grid & Schema Structure Inspector

| Inline Data Grid & Live Cell Editing | Table Structure & Column Schema Inspector |
|:---:|:---:|
| <img src="docs/screenshots/table-editor-light.png" alt="Inline Table Editing and Data Grid (Light Mode)" width="100%" /> | <img src="docs/screenshots/table-structure-light.png" alt="Table Structure, Indexes and Schema Inspector" width="100%" /> |
| *Live inline cell editing, type badges, pending mutations bar, and instant commit* | *Deep schema inspection: data types, nullable constraints, indexes, and primary keys* |

### ☍ Interactive ERD Visualizer & Modern SQL Workspace

| Interactive Entity Relationship Diagram (ERD) | Modern SQL Editor & Tabular Results Grid |
|:---:|:---:|
| <img src="docs/screenshots/erd-visualizer-light.png" alt="Interactive ERD Visualizer (Light Mode)" width="100%" /> | <img src="docs/screenshots/workspace-query-light.png" alt="SQL Query Workspace Light" width="100%" /> |
| *Visual schema mapping with SVG foreign-key connector curves and zoom/pan* | *CodeMirror 6 SQL Editor with multi-column tabular results execution* |

### 🎯 Developer Productivity & Unified Connection Hub

| Multi-Engine Connection Hub | Command Palette (`Ctrl+K`) |
|:---:|:---:|
| <img src="docs/screenshots/connection-light.png" alt="Connection Hub (Light Mode)" width="100%" /> | <img src="docs/screenshots/command-palette-light.png" alt="Fast Command Palette (Light Mode)" width="100%" /> |
| *Frameless custom title bar, saved profiles, and multi-engine driver support* | *Keyboard-first fuzzy search across tables, commands, and themes* |

---

## Why KanosClient over Beekeeper Studio

| Metric | Beekeeper Studio | KanosClient |
|---|---|---|
| Startup time | 2.5 – 4.5 s (Electron cold-start) | **< 300 ms** (native OS webview) |
| Idle RAM | 300 – 650 MB | **35 – 70 MB** |
| Grid at 50 k rows | Tabulator freezes / drops frames | **60 fps virtualised scroller** (Milestone 4) |
| Query threading | Single Node.js event loop | **Multi-threaded Tokio** — queries never block UI |
| Type safety | JavaScript runtime coercions | **Rust/Serde compile-time contracts** |
| Secret persistence | Credentials serialised to Electron SQLite | **Zero plaintext secret storage** |
| SSH security | No `known_hosts` enforcement | **Strict known-host verification; fail-closed** |
| Paywall | AI, cloud, JSON viewer behind "Ultimate" | **All features open — no licence tiers** |
| Account required | Yes (cloud features) | **Never — 100 % local by design** |

For the full feature gap analysis and roadmap see [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md).

---

## Installation & Platform Notes

Pre-built binaries for Linux, macOS, and Windows are available on the [Releases](https://github.com/samar1121/KanosClient/releases) page.

### macOS (`.dmg`)
1. Download the `.dmg` and drag `KanosClient.app` to your `/Applications` folder.
2. **First-time launch (Gatekeeper)**:
   Because KanosClient is an open-source build distributed without an Apple Developer ID certificate, macOS Gatekeeper may show:
   > *"“KanosClient” is damaged and can’t be opened. You should move it to the Trash."*
   
   To permit execution, open **Terminal** and strip the quarantine flag:
   ```sh
   xattr -cr /Applications/KanosClient.app
   ```
   *(Alternatively, right-click `KanosClient.app` in Finder, select **Open**, and confirm **Open**).*

### Linux (`.deb` & `.rpm`)
- Debian / Ubuntu / Mint: `sudo dpkg -i KanosClient_*.deb`
- Fedora / RHEL / openSUSE: `sudo rpm -Uvh KanosClient-*.rpm`

### Windows (`.msi` & `.exe`)
- Run the installer. If Windows SmartScreen displays *"Windows protected your PC"*, click **More info** → **Run anyway**.

---

## Development

The commands below assume this application directory (`kanoclient/`). You can also run
`cargo tauri dev` or `cargo tauri build` from the parent `KanosClient/` workspace; its npm
scripts forward frontend hooks into this directory. Install frontend dependencies from the
workspace root with `npm run install:frontend`.

### Prerequisites

| Dependency | Notes |
|---|---|
| Rust/Cargo stable | Tested with Cargo 1.98.1; lockfile may require newer than the scaffold minimum |
| Node.js 22.12+ and npm | Tested with Node 22.22.1 |
| Tauri CLI v2 | `cargo install tauri-cli --version 2.11.5 --locked` |
| Linux | WebKitGTK 4.1, GTK dev libs, OpenSSL, libxdo, AppIndicator, build tools |
| Windows | Visual Studio C++ Build Tools, Windows SDK, WebView2 |
| macOS | Xcode command-line tools |

Full Tauri prerequisites: <https://v2.tauri.app/start/prerequisites/>

### Quick Start

```sh
npm ci
cargo tauri dev
```

Tauri starts Vite on the strict port 5173. `npm run dev` alone is a browser UI preview;
database commands and native dialogs require the full desktop runtime.

### Validation and Build Commands

```sh
# Type-check frontend and generate tsconfig diagnostics
npm run check

# Frontend workflow/unit tests (30 tests)
npm test

# Browser layout/interaction tests (15 Playwright tests)
npm run test:ui

# Production frontend build
npm run build

# Rust unit and integration tests (run from src-tauri/)
cargo test --locked

# Debug native executable without installer
cargo tauri build --debug --no-bundle -- --locked

# Release build + host-platform installer
cargo tauri build -- --locked
```

### Browser UI Tests

```sh
# Chrome must be installed, or:
npx playwright-core install chromium
# Override browser path:
KANOS_BROWSER_PATH=/usr/bin/chromium npm run test:ui
```

Tests start a temporary local server, mock all native IPC, and write ignored screenshots to
`test-artifacts/`. They cover: default light theme, light/dark responsive layouts (1514×840,
1280×720, 1000×600), checkbox/footer bounds, expanded SSH, saved-connection search/reset, busy
feedback, Enter submission, live editor theme changes (text/selection/undo preserved), and
table page-size control.

---

## Architecture Overview

```
kanoclient/
├── src/                        # Svelte 5 frontend
│   ├── App.svelte              # Root component, theme, routing
│   ├── lib/
│   │   ├── stores/             # Svelte 5 rune state
│   │   │   ├── connection.svelte.ts   # Active session, server info, reconnect backoff
│   │   │   ├── tabs.svelte.ts         # Tab models, dirty state, drag-and-drop order
│   │   │   ├── schema.svelte.ts       # DB/schema tree
│   │   │   ├── history.svelte.ts      # Query history
│   │   │   └── savedQueries.svelte.ts # Saved query library
│   │   ├── components/
│   │   │   ├── ConnectionForm/        # Connection manager + SSH + context menu & deletion
│   │   │   ├── QueryEditor/           # CodeMirror 6 SQL editor + cancellation
│   │   │   ├── ResultsTable/          # Virtualised 60fps query result grid
│   │   │   ├── TableEditor/           # Typed cell CRUD, FilterBar, ColumnFilterModal
│   │   │   │   ├── TableView.svelte   # Main table data view + FK jump icons
│   │   │   │   ├── TableProperties.svelte # Structure, DDL, FK relations, ALTER TABLE
│   │   │   │   ├── FilterBar.svelte   # Visual pill-based filter builder
│   │   │   │   └── ColumnFilterModal.svelte # Column visibility picker
│   │   │   ├── Sidebar/               # Schema tree, saved queries, search + context menu
│   │   │   ├── TabBar/                # Reorderable drag-and-drop tabs + context menu
│   │   │   ├── MenuBar/               # Desktop application top menu bar (File, Edit, View, Database, Help)
│   │   │   ├── ContextMenu/           # Reusable desktop context menu with bounds clamping
│   │   │   ├── ExportModal/           # CSV / JSON / SQL INSERT export
│   │   │   ├── ImportModal/           # CSV / JSON import wizard
│   │   │   ├── CellInspector/         # Slide-over rich cell inspector (JSON, timestamps)
│   │   │   ├── CommandPalette/        # Cmd/Ctrl+K global fuzzy action palette
│   │   │   ├── ErdViewer/             # Interactive ERD / FK relationship visualiser
│   │   │   ├── SchemaDiff/            # Schema diff & migration DDL generator
│   │   │   ├── ShortcutsModal/        # Keyboard shortcut reference (Ctrl+/)
│   │   │   ├── Modal/                 # BaseModal shared primitive
│   │   │   └── Toast/                 # Notifications
│   │   ├── editorTheme.ts             # CodeMirror compartment theming
│   │   ├── themes.ts                  # Multi-theme palette (One Dark/Light Pro, VS Code, Dracula, Nord, GitHub)
│   │   ├── clipboardFormats.ts        # SQL IN clause, Markdown, TSV, CSV, SQL INSERT formatting
│   │   ├── editorFormatting.ts        # sql-formatter integration
│   │   ├── tabPersistence.ts          # Save/restore tabs via IPC
│   │   ├── connectionPolicy.ts        # Capability gating per engine
│   │   ├── sql.ts                     # SQL utilities
│   │   └── tableData.ts               # Table data helpers
│   └── main.ts                        # Entry point
│
└── src-tauri/                  # Rust backend
    ├── capabilities/           # Tauri v2 security capabilities (wildcard multi-window)
    │   └── default.json        # Window capabilities for IPC, events, dialogs
    └── src/
        ├── lib.rs              # Tauri builder + command registration
        ├── state.rs            # AppState (sessions, app.db handle)
        ├── error.rs            # KanosError / KanosResult
        ├── ssh/                # SSH tunnel (russh, known_hosts)
        ├── db/
        │   ├── mod.rs          # DatabaseDriver trait + factory
        │   ├── types.rs        # All shared Serde types
        │   ├── sqlite.rs       # ✅ Production-stabilised
        │   ├── postgres.rs     # ⚠️  Experimental
        │   ├── mysql.rs        # ⚠️  Experimental
        │   ├── sqlserver.rs    # ⚠️  Experimental
        │   ├── redis.rs        # ⚠️  Experimental
        │   └── mongodb.rs      # ⚠️  Experimental (JSON command mode)
        └── commands/
            ├── connection.rs   # connect, disconnect, test_connection, create_new_window
            ├── query.rs        # execute_query
            ├── data.rs         # select_top, apply_changes, get_primary_keys
            ├── schema.rs       # list_tables, list_columns, list_indexes …
            ├── export.rs       # export_to_csv, export_to_json, export_table
            └── appdb.rs        # Persistence: connections, tabs, history, settings
```

### Key Rust Dependencies

| Crate | Purpose |
|---|---|
| `tauri 2` | Desktop shell, IPC bridge, capabilities |
| `rusqlite 0.32 (bundled)` | SQLite driver + app-level `app.db` |
| `tokio-postgres`, `deadpool-postgres` | PostgreSQL driver (async, pooled) |
| `sqlx (mysql, sqlite)` | MySQL/MariaDB driver |
| `tiberius` | SQL Server driver |
| `redis` (async) | Redis driver |
| `mongodb 3`, `bson 2` | MongoDB driver with Extended JSON |
| `russh`, `russh-keys` | SSH tunnel |
| `serde`, `serde_json` | IPC serialisation |
| `tokio (full)` | Async runtime |
| `csv` | CSV serialisation |
| `regex` | SQL script splitting |

---

## First SQLite Workflow

1. Select **SQLite** in the connection manager.
2. Enter a file path, browse an existing database, or type `:memory:` for a disposable session.
   Connect can create a new file; Test never creates a missing file.
3. Name/save a file-backed connection if you want its tabs restored on reconnect.
4. Run a script in a query tab, for example:

   ```sql
   CREATE TABLE IF NOT EXISTS tasks (
     id INTEGER PRIMARY KEY,
     title TEXT NOT NULL,
     completed INTEGER NOT NULL DEFAULT 0
   );
   INSERT INTO tasks (title) VALUES ('Try KanosClient');
   SELECT * FROM tasks;
   ```

5. Refresh the sidebar and open `tasks`. Double-click a cell or press Enter to edit, choose the
   value type (text, integer, real, NULL, default), then Apply. NULL, empty text, and
   omitted/default insert values are distinct.
6. Select rows to delete; Apply commits the batch transactionally. Discard drops pending edits.
   Navigation, disconnect, and tab-close request confirmation when edits are pending.
7. Export a SELECT result as CSV or JSON using a native save dialog.

### Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl/Cmd+Enter` | Run selection or full script |
| `Ctrl/Cmd+T` / `Ctrl/Cmd+N` | New query tab |
| `Ctrl/Cmd+W` | Close current tab |
| `Ctrl/Cmd+Shift+N` | Open new window (multi-window concurrent connections) |
| `Ctrl/Cmd+K` | Open Command Palette |
| `Ctrl/Cmd+/` | Toggle line comment / Open shortcuts reference |
| `Ctrl/Cmd+Shift+F` | Format SQL |
| `Ctrl/Cmd+B` | Toggle sidebar |
| `Ctrl/Cmd+L` | Focus sidebar search |
| `F5` | Refresh schema |
| `Ctrl/Cmd+=` / `Ctrl/Cmd+-` | Zoom In / Zoom Out |
| `Ctrl/Cmd+0` | Reset Zoom |
| `F11` | Toggle Full Screen |
| `Ctrl/Cmd+Shift+Q` | Disconnect active session |

---

## Security and Storage

- **No password persistence.** Saved connections strip passwords, SSH passphrases, and
  credential-bearing URLs before writing to `app.db`. Re-enter credentials after loading a
  saved connection.
- **App metadata** is stored at `app_data_dir()/app.db`:
  Linux default: `$XDG_DATA_HOME/io.kanosdb.kanoclient/app.db` (`~/.local/share/…` if `$XDG_DATA_HOME` unset).
  Unix directory and file permissions are restricted to the owner (`0700` / `0600`).
- **SSH** verifies `~/.ssh/known_hosts`. Unknown, changed, or revoked host keys fail closed
  with the fingerprint displayed. Never blindly accept a key obtained from the same untrusted
  connection.
- **Read-only SQLite** uses native enforcement. Mutation commands are blocked on every
  read-only connection regardless of engine.
- **CSP** is enabled. Unused shell, clipboard-read, and arbitrary filesystem capabilities are
  not granted to the frontend. Export paths require native dialog authorisation.
- **Legacy path** (`~/.local/share/kanoclient/app.db`) is not imported automatically. Back it
  up and migrate manually if needed.

---

## CI and Release Workflow

`.github/workflows/ci.yml` runs frontend checks/tests and Rust tests on Ubuntu runners
for branch pushes and pull requests (optimized to minimize GitHub Actions credit consumption).
Manual dispatch can target frontend or Rust independently. Multi-platform installers (Linux,
Windows, macOS) are built during tagged releases via `.github/workflows/release.yml`.

`.github/workflows/release.yml` builds installers for `v*` tags and creates a draft GitHub
Release. Push a version tag after bumping `package.json` and `Cargo.toml`:

```sh
git tag v0.2.3 && git push origin v0.2.3
```

Releases are not code-signed or notarised by this workflow. Downloads from a private
repository require repository access.

---

## MongoDB Current Implementation

MongoDB uses a JSON command format, not a mongosh shell. Each execution accepts **one JSON
command object** and supports: `find`, `aggregate`, `insertOne`, `deleteOne`, `updateOne`,
`updateMany`, `deleteMany`, `countDocuments`. Extended JSON preserves BSON types (ObjectId,
DateTime, Decimal128, Binary). The table editor supports multiline nested-document editing
with recursive Extended JSON conversion.

Limitations: no shell expressions, no `insertMany`, no aggregation pipeline builder (yet),
no MongoDB-aware autocomplete. A mongosh runtime and Compass-style workflow are intentionally
deferred — see [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md) Milestone 8.

---

## Current Limitations

- **Remote drivers are experimental.** Generated SQL, type conversion, and TLS need further
  hardening. Use disposable databases and least-privilege accounts.
- **No server-side query cancellation for remote drivers.** The ⏹ Cancel button interrupts the
  local Tokio task but does not send `pg_cancel_backend` or `KILL QUERY` to the remote server.
  The query will continue running server-side until it completes naturally.
- **Export reruns the SQL** and writes only the first result set, not a snapshot. All statements
  in a script execute. Do not export scripts with side effects unless you intend to rerun them.
- **No tab-level transaction affinity.** Multi-statement `BEGIN … COMMIT` workflows across
  multiple query runs are not guaranteed to share the same connection.
- **CSV** writes NULL as an empty field and does not neutralise spreadsheet injection. Be
  careful opening untrusted exports in spreadsheet software. JSON refuses duplicate column names.
- **Database switching** requires reconnecting; a schema name is not used as a fake switch.
- **No OS keychain integration, installer signing/notarisation, or auto-update** in the current
  release.
- Windows safe-file export rejects overwrites; a new filename is required.

---

## Validation — Current Pass

| Check | Result |
|---|---|
| `npm run check` | **0 errors, 0 warnings** |
| `npm test` | **30 tests passed** |
| `npm run test:ui` | **15 browser E2E tests passed** |
| `npm run build` | Passed; nonblocking large-chunk warning suppressed (`chunkSizeWarningLimit: 1000`) |
| `cargo test --locked` | **57 tests passed** |
| Cargo/Tauri debug build | Linux native executable produced |
| Debian packaging | `.deb` produced locally |
| `npm audit --omit=dev` | No reported vulnerabilities |
| GitHub Actions `v0.2.3` | Multi-platform packaging workflow validated; `.github/release-template.md` architecture and 1-day artifact retention active |
| User desktop smoke test | Startup and SQLite use confirmed |

Native interactive dialogs and full desktop acceptance remain unverified in CI. The terminal
integration emits an unrelated TTY teardown error after successful test/build output; results
above reflect explicit compiler and test reports.
