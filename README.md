# KanosClient

Cross-platform desktop database client built with **Tauri 2 + Rust + Svelte 5**, with a Beekeeper-inspired workspace. Cargo/Tauri are the desktop development/build entry points; Vite builds the webview frontend.

**Status: active development, not a production-ready multi-database client.** SQLite is the first stabilization target. PostgreSQL, MySQL/MariaDB, SQL Server, Redis, and MongoDB implementations exist but still need the correctness/security and real-engine integration gates in [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md).

## Development

The commands below assume this application directory (`kanoclient/`). You can also run `cargo tauri dev` or `cargo tauri build` from the parent `KanosClient/` workspace: its npm scripts forward frontend hooks into this directory. From the workspace root, install frontend dependencies with `npm run install:frontend`.

Prerequisites:

- Current stable Rust/Cargo. This pass was tested with Cargo 1.98.1; the dependency lockfile may require newer Rust than the scaffold's historical minimum.
- Node.js 22.12+ and npm (tested with Node 22.22.1).
- Tauri CLI v2: `cargo install tauri-cli --version 2.11.5 --locked`.
- Native Tauri prerequisites for your operating system: <https://v2.tauri.app/start/prerequisites/>.
  - Linux: WebKitGTK 4.1, GTK development libraries, OpenSSL, libxdo, an AppIndicator implementation, build tools, and bundler tools.
  - Windows: Visual Studio C++ Build Tools, Windows SDK, and WebView2.
  - macOS: Xcode command-line tools.

```sh
npm ci
cargo tauri dev
```

Tauri starts Vite on the configured strict port 5173. `npm run dev` alone is a browser UI preview: database commands and native dialogs require the desktop runtime.

```sh
# Validation
npm run check
npm test
npm run build

# Run from src-tauri/
cargo test --locked

# Run from this directory: native executable without installer
cargo tauri build --debug --no-bundle -- --locked

# Optimized native executable and host-platform bundles
cargo tauri build -- --locked
```

Build installers on each target OS rather than assuming Cargo can produce every installer on Linux. `.github/workflows/ci.yml` runs frontend checks/tests once and Rust tests on Linux, Windows, and macOS for branch pushes and pull requests. For manually dispatched CI runs, the frontend and Rust suites can be selected independently; normal pushes, pull requests, and release-tag pushes always run both. `.github/workflows/release.yml` builds installers for version tags and creates a draft GitHub Release after packaging succeeds. A manual release run can target an existing version tag and optionally skip frontend or Rust checks; both checks are enabled by default. It assumes **this application directory is the Git repository root**.

To prepare a versioned draft release, push a `v*` tag after updating the app version, for example `git tag v0.1.1 && git push origin v0.1.1`. A tag push runs all checks and builds; if packaging succeeds, it creates a **draft GitHub Release** with the installers and generated release notes. Alternatively, start **KanosClient Release** with **Run workflow**, enter an existing version tag, and choose whether to run each test suite. Skipping checks is an explicit manual-release override; review the draft before publishing. Downloads from a private repository are only available to people with repository access. Releases are not code-signed or notarized by this workflow.

## UI theming and browser checks

The connection manager has a responsive saved-connections sidebar, searchable entries, a configuration/help layout, and a persistent action footer. Long forms scroll without pushing Test, Save, or Connect out of view.

Light/dark themes cover native dropdowns and the SQL editor, including syntax, gutters, selections, and completion menus. New installs open in light mode by default; a previously saved theme preference is restored. Switching themes updates the existing editor without resetting query text, selection, or undo history. Native dropdown selection highlights may still follow the operating system.

```sh
# From this directory or the workspace root (Chrome installed on this Linux machine)
npm run test:ui

# If no supported browser is installed, from this application directory:
npx playwright-core install chromium
```

Tests use installed `/usr/bin/google-chrome` when available, otherwise Playwright's installed Chromium. Set `KANOS_BROWSER_PATH` to override the browser executable. They start and close their own temporary local server/browser profile, mock native IPC without connecting to databases, and write ignored screenshots to `test-artifacts/`. Eleven checks cover light/dark desktop layouts down to 1000×600, checkbox/footer bounds, expanded SSH, saved search/reset, busy feedback, Enter submission, live editor theme changes with text/selection/undo preservation, and table page-size control colors/pagination payloads. Native WebKit/popup/dialog/database behavior still needs desktop acceptance testing.

## First SQLite workflow

1. Select **SQLite** in the connection manager.
2. Enter a file path, browse an existing database, or enter `:memory:` for a disposable session. Connect can create a new file; Test never creates a missing file.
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

5. Refresh the sidebar and open `tasks`. Double-click a cell or press Enter to edit, select the value type, then Apply. NULL, empty text, and omitted/default insert values are distinct.
6. Select rows to delete; Apply commits the batch transactionally. Discard drops pending edits. Navigation/disconnect/tab close requests confirmation when edits are pending.
7. Export a SELECT result as CSV/JSON using a native save dialog and native destination authorization.

The query UI supports multiple result sets, Ctrl/Cmd+Enter to run a selection (or the full document), Ctrl/Cmd+/ comments, Ctrl/Cmd+Shift+F formatting, Ctrl/Cmd+T/W tabs, and Ctrl/Cmd+L sidebar search. Saved query-tab SQL and table identity restore against the **saved connection ID**, not the ephemeral live session UUID.

SQLite mutation batches use bound values and rollback-on-drop transactions. The frontend locks primary-key edits, generated columns, binary values, and unsafe key identities. BLOBs and integers beyond JavaScript's safe precision are explicitly tagged instead of being silently converted to text/rounded numbers; use SQL for editing them. SQLite runtime types, not just declared column affinity, determine edit modes.

## Security and storage

- Saved connections **do not persist passwords, SSH/bastion passwords, or key passphrases**. Reenter credentials after loading a saved connection. Secrets used for the current session remain in memory; no OS credential-store integration is claimed.
- Connection URLs are session-only. Saving a nonempty URL is rejected rather than accidentally replacing it with default endpoint fields. The frontend can connect with a URL without saving it.
- App metadata is stored at Tauri's platform `app_data_dir()/app.db` (Linux normally `$XDG_DATA_HOME/io.kanosdb.kanoclient/app.db`, with `~/.local/share` as the XDG default). This is distinct from databases you connect to. Unix app-storage directory/file permissions are restricted to the owner.
- The former `~/.local/share/kanoclient/app.db` is **not imported automatically**. Back it up before migrating structured connections/tabs manually. Existing rows at the new location are migrated and scrubbed; SQLite secure-delete/WAL cleanup cannot erase backups, snapshots, filesystem remnants, or copies at the old location.
- SSH verifies the user's `~/.ssh/known_hosts`. Unknown, changed, or revoked keys fail closed with a fingerprint. Verify host fingerprints independently and provision trusted entries with your normal OpenSSH workflow. Never blindly accept a key obtained from the same untrusted network connection.
- SSH key-file/password authentication is available. Agent auth, jump hosts, URL/socket overrides through SSH, and MongoDB-over-SSH currently fail explicitly rather than silently bypassing the tunnel.
- Read-only SQLite uses native enforcement. Arbitrary query execution on remote read-only workspaces is blocked until the relevant drivers implement trustworthy enforcement. Data-editor mutations are blocked on every read-only connection.
- CSP is enabled. Unused shell/filesystem/clipboard-read capabilities are not granted to the frontend. Custom export paths require native authorization; JavaScript file dialogs alone are not treated as filesystem authorization.

## Current limitations

- Remote drivers remain experimental. In particular, generated SQL/type conversion/TLS need further hardening, and SQL Server still has unsupported trait operations. Use disposable databases and least-privilege accounts.
- MongoDB currently uses KanosClient's JSON command format, not a `mongosh` shell or a full MongoDB Compass workflow. One JSON command object can be run at a time; supported commands are `find`, `aggregate`, `insertOne`, and `deleteOne`. Multiple pasted commands, `insertMany`, shell expressions, and MongoDB-aware autocomplete are not implemented. JSON formatting and multiline nested-document editing use Extended JSON to preserve BSON types. A mongosh runtime and Compass-style tools are future roadmap items, not current features.
- Query cancellation, backend cursors/result caps, and streaming export progress are not implemented. Long queries can occupy a session; disconnect reports a bounded busy error instead of hanging indefinitely.
- Export **reruns the SQL** and writes only its first result set, not a snapshot of the displayed rows. All statements in a script execute. Do not export scripts with side effects unless you deliberately intend to run them again.
- Drivers still buffer result sets in memory. Frontend virtual scrolling does not bound backend result memory.
- CSV writes NULL as an empty field and does not neutralize spreadsheet formulas. Be careful opening untrusted exports in spreadsheet software. JSON refuses duplicate column names; use distinct SQL aliases.
- Safe new-file exports are supported on Linux/macOS/Windows; Windows currently requires a new filename and rejects overwrite. Symlink/reparse-point paths are rejected. Some filesystems lack the hard-link support needed for no-clobber publication.
- Database switching requires reconnecting; a schema name is not used as a fake database switch.
- No automatic legacy-data import, OS keychain integration, installer signing/notarization, pixel-perfect Beekeeper parity, or live remote-database/SSH integration is claimed.

## Validation in this pass

- `npm run check`: **0 errors, 0 warnings**.
- `npm test`: **27 tests passed** (workflow payloads/state, persistence, type safety, shutdown guards, Svelte compilation).
- `npm run test:ui`: **11 browser regression tests passed**.
- `npm run build`: passed, with a nonblocking large-chunk warning.
- `cargo test --locked`: **57 tests passed** (SQLite, persistence, SSH, export, serialization); existing remote-driver warnings remain.
- Cargo/Tauri native debug build: Linux executable produced at `src-tauri/target/debug/kanoclient`.
- Debian debug packaging: passed locally; produced `src-tauri/target/debug/bundle/deb/KanosClient_0.1.0_amd64.deb`.
- Isolated startup smoke test: GTK backend initialization failed in this environment before application setup. Interactive desktop behavior remains unverified.
- Dependency audit: no reported production npm vulnerabilities; two low-severity development-tooling findings via `vite-plugin-svelte` / `deepmerge`, with no available fix in the report.

Native interactive dialogs and full desktop acceptance remain unverified. The terminal integration emits an unrelated TTY teardown error even after successful test/build output; results above reflect the explicit compiler/test reports. See the plan for remaining release gates.
