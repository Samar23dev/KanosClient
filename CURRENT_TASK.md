# opencode Test Runner Instructions

You are a **test runner only**. Do NOT modify any source files.
Your only job: run the validation suite below, capture all output, and report results clearly.

## Working Directory

`/home/samar/projects/KanosClient/kanoclient`

## Commands to Run (in order, run ALL even if one fails)

```sh
npm run check
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

## How to Report Results

For each command output a block like:

```
✅ npm run check   — 0 errors, 0 warnings
✅ npm test        — 27 passed
✅ npm run build   — passed
✅ cargo test      — 57 passed
```

or for failures:

```
❌ cargo test      — 1 failure

ERRORS:
  ...
```

## Rules

- Do NOT edit any file for any reason whatsoever.
- Do NOT attempt to fix failures — just report them verbatim with full output.
- Include the full stderr/stdout for every failure.
- If a command times out after 120s, report it as TIMEOUT.

## What was just implemented (for context only — do not change it)

Antigravity implemented **Milestone 5d: Foreign-Key Navigation**:

- **Rust Backend**:
  - `src-tauri/src/db/types.rs`: Added `TableRelation` struct (`constraint_name`, `from_table`, `from_column`, `to_table`, `to_column`, `schema`).
  - `src-tauri/src/db/mod.rs`: Added `list_relations` method to `DatabaseDriver` trait.
  - `src-tauri/src/db/sqlite.rs`: Implemented `list_relations` via `pragma_foreign_key_list`.
  - `src-tauri/src/commands/schema.rs`: Added `list_relations` command handler.
  - `src-tauri/src/lib.rs`: Registered `schema::list_relations`.
- **Frontend UI**:
  - `TableProperties.svelte`: Added "Relations" tab showing all foreign keys, target tables, and target columns.
  - `TableView.svelte`:
    - Concurrently loads table foreign key relations.
    - Renders interactive `↗` jump buttons on cells containing foreign keys.
    - Clicking the jump button navigates directly to the target table.
  - `App.svelte`: Wired `onNavigateFk` to open target table tabs.
  - Updated `IMPLEMENTATION_PLAN.md`.
