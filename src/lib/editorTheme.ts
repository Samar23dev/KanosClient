import { EditorView } from '@codemirror/view';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { tags } from '@lezer/highlight';

import { isDarkTheme } from './themes';

const highlighting = syntaxHighlighting(HighlightStyle.define([
  { tag: tags.keyword, color: 'var(--syntax-keyword)' },
  { tag: [tags.string, tags.special(tags.string)], color: 'var(--syntax-string)' },
  { tag: [tags.number, tags.bool, tags.null], color: 'var(--syntax-number)' },
  { tag: tags.comment, color: 'var(--syntax-comment)', fontStyle: 'italic' },
  { tag: [tags.function(tags.variableName), tags.standard(tags.name)], color: 'var(--syntax-function)' },
  { tag: [tags.operator, tags.punctuation], color: 'var(--syntax-operator)' },
  { tag: [tags.name, tags.typeName], color: 'var(--text-primary)' },
]));

export function editorTheme(theme: string) {
  const isDark = isDarkTheme(theme);
  return [EditorView.theme({
    '&': { height: '100%', fontSize: '13px', color: 'var(--text-primary)', backgroundColor: 'var(--bg-primary)' },
    '&.cm-focused': { outline: 'none' },
    '.cm-scroller': { overflow: 'auto', fontFamily: 'var(--font-mono)' },
    '.cm-content': { caretColor: 'var(--accent-hover)' },
    '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--accent-hover)' },
    '.cm-gutters': { color: 'var(--text-muted)', backgroundColor: 'var(--bg-secondary)', borderRight: '1px solid var(--border)' },
    '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--bg-hover)' },
    '.cm-activeLineGutter': { color: 'var(--text-primary)' },
    '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': { backgroundColor: 'var(--editor-selection)' },
    '.cm-matchingBracket': { color: 'var(--text-primary)', backgroundColor: 'var(--bg-selected)', outline: '1px solid var(--border)' },
    '.cm-tooltip': { color: 'var(--text-primary)', backgroundColor: 'var(--bg-secondary)', border: '1px solid var(--border)' },
    '.cm-tooltip-autocomplete > ul > li[aria-selected]': { color: 'var(--text-primary)', backgroundColor: 'var(--editor-selection)' },
    '.cm-completionMatchedText': { color: 'var(--accent-hover)', textDecoration: 'none', fontWeight: '600' },
    '.cm-completionDetail': { color: 'var(--text-muted)' },
  }, { dark: isDark }), highlighting];
}
