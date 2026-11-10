<script lang="ts">
  import { onMount } from 'svelte';
  import { EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, drawSelection } from '@codemirror/view';
  import { EditorState, Compartment } from '@codemirror/state';
  import { defaultKeymap, history, historyKeymap, toggleLineComment } from '@codemirror/commands';
  import { autocompletion, completionKeymap } from '@codemirror/autocomplete';
  import { sql, SQLite, MySQL, PostgreSQL, MSSQL } from '@codemirror/lang-sql';
  import { bracketMatching } from '@codemirror/language';
  import { editorTheme } from '$lib/editorTheme';
  import { formatMongoCommand } from '$lib/editorFormatting';
  import { format as formatSql } from 'sql-formatter';

  interface Props {
    value?: string;
    theme?: 'light' | 'dark';
    dialect?: 'postgres' | 'mysql' | 'sqlite' | 'mssql' | 'mongodb' | 'generic';
    tableNames?: string[];
    schema?: Record<string, string[]>;
    onRun?: (sql: string) => void;
    onChange?: (sql: string) => void;
    readonly?: boolean;
  }
  let { value = '', theme = 'dark', dialect = 'generic', tableNames = [], schema = {}, onRun, onChange, readonly = false }: Props = $props();
  let editorContainer: HTMLDivElement;
  let view = $state.raw<EditorView | null>(null);
  let formatError = $state<string | null>(null);
  const language = new Compartment();
  const editable = new Compartment();
  const appearance = new Compartment();
  const dialectMap = { postgres: PostgreSQL, mysql: MySQL, sqlite: SQLite, mssql: MSSQL, mongodb: undefined, generic: undefined };

  function sqlLanguage() {
    const tables: Record<string, string[]> = Object.create(null);
    for (const table of tableNames) tables[table] = schema[table] ?? [];
    Object.assign(tables, schema);
    return sql({ dialect: dialectMap[dialect], schema: tables });
  }

  function runSelection(editor: EditorView) {
    const selection = editor.state.selection.main;
    const text = selection.empty ? editor.state.doc.toString() : editor.state.sliceDoc(selection.from, selection.to);
    onRun?.(text);
    return true;
  }

  export function format() {
    if (!view || readonly) return;
    const selection = view.state.selection.main;
    const from = selection.empty ? 0 : selection.from;
    const to = selection.empty ? view.state.doc.length : selection.to;
    try {
      if (dialect === 'mongodb') {
        const formatted = formatMongoCommand(view.state.sliceDoc(from, to));
        view.dispatch({ changes: { from, to, insert: formatted } });
        formatError = null;
        return;
      }
      const languages = { postgres: 'postgresql', mysql: 'mysql', sqlite: 'sqlite', mssql: 'transactsql', generic: 'sql' } as const;
      const formatted = formatSql(view.state.sliceDoc(from, to), { language: languages[dialect] });
      view.dispatch({ changes: { from, to, insert: formatted } });
      formatError = null;
    } catch (e) {
      formatError = dialect === 'mongodb'
        ? `Could not format MongoDB JSON: ${String(e)}`
        : `Could not format SQL: ${String(e)}`;
    }
  }

  onMount(() => {
    const editor = new EditorView({
      parent: editorContainer,
      state: EditorState.create({
        doc: value,
        extensions: [
          lineNumbers(), highlightActiveLine(), highlightActiveLineGutter(), drawSelection(), bracketMatching(), history(),
          appearance.of(editorTheme(theme)),
          language.of(sqlLanguage()), editable.of([EditorView.editable.of(!readonly), EditorState.readOnly.of(readonly)]),
          autocompletion(),
          keymap.of([
            { key: 'Mod-Enter', run: runSelection },
            { key: 'F5', run: runSelection },
            { key: 'Mod-/', run: toggleLineComment },
            { key: 'Mod-Shift-f', run: () => { format(); return true; } },
            ...completionKeymap, ...defaultKeymap, ...historyKeymap,
          ]),
          EditorView.updateListener.of(update => {
            if (update.docChanged) onChange?.(update.state.doc.toString());
          }),

        ],
      }),
    });
    view = editor;
    return () => { editor.destroy(); view = null; };
  });

  $effect(() => {
    view?.dispatch({ effects: appearance.reconfigure(editorTheme(theme)) });
  });
  $effect(() => {
    const extension = sqlLanguage();
    view?.dispatch({ effects: language.reconfigure(extension) });
  });
  $effect(() => {
    view?.dispatch({ effects: editable.reconfigure([EditorView.editable.of(!readonly), EditorState.readOnly.of(readonly)]) });
  });
  $effect(() => {
    if (view && value !== view.state.doc.toString()) {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: value } });
    }
  });

  export function getValue() { return view?.state.doc.toString() ?? value; }
  export function setValue(newValue: string) {
    if (view && newValue !== view.state.doc.toString()) view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: newValue } });
  }
  export function focus() { view?.focus(); }
</script>

<div class="editor-shell">
  {#if formatError}<div class="format-error" role="alert">{formatError}</div>{/if}
  <div class="editor-container" bind:this={editorContainer}></div>
</div>

<style>
  .editor-shell { display: flex; flex-direction: column; height: 100%; overflow: hidden; }
  .editor-container { flex: 1; min-height: 0; overflow: hidden; }
  .format-error { padding: 0.375rem; font-size: 0.75rem; color: #f87171; }
</style>
