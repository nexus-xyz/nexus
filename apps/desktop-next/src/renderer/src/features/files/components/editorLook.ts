import { HighlightStyle, syntaxHighlighting } from '@codemirror/language'
import type { Extension } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { tags as t } from '@lezer/highlight'

// The colours of code in the conversation and in Changes (the two GitHub themes of ui/highlight), for both themes.
const colours = HighlightStyle.define([
  { tag: [t.keyword, t.modifier, t.operatorKeyword, t.operator], color: 'var(--color-code-keyword)' },
  { tag: [t.string, t.special(t.string), t.regexp, t.attributeValue], color: 'var(--color-code-string)' },
  { tag: [t.number, t.bool, t.null, t.atom, t.standard(t.typeName), t.constant(t.variableName), t.propertyName], color: 'var(--color-code-value)' },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.definition(t.function(t.variableName)), t.className, t.attributeName], color: 'var(--color-code-name)' },
  { tag: [t.typeName, t.namespace], color: 'var(--color-code-type)' },
  { tag: t.tagName, color: 'var(--color-code-tag)' },
  { tag: [t.comment, t.meta], color: 'var(--color-code-comment)' },
  { tag: t.heading, fontWeight: '600' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strong, fontWeight: '600' },
  { tag: [t.link, t.url], textDecoration: 'underline' },
])

const look = EditorView.theme({
  '&': { height: '100%', fontSize: '12px', color: 'var(--color-foreground)', backgroundColor: 'transparent' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.6' },
  '.cm-content': { padding: '8px 0', caretColor: 'var(--color-foreground)' },
  '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--color-foreground)' },
  '.cm-gutters': { backgroundColor: 'var(--color-cover)', color: 'var(--color-faint)', border: 'none' },
  '.cm-git': { width: '6px' },
  '.cm-git .cm-gutterElement': { position: 'relative' },
  '.cm-tooltip': { border: '1px solid var(--color-border)', backgroundColor: 'var(--color-menu)', color: 'var(--color-foreground)', overflow: 'hidden' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul': { fontFamily: 'var(--font-mono)', maxHeight: '240px' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul > li': { padding: '3px 10px', lineHeight: '18px' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]': { backgroundColor: 'var(--color-selected)', color: 'var(--color-foreground)' },
  '.cm-completionDetail': { color: 'var(--color-faint)', fontStyle: 'normal', marginLeft: '12px' },
  '.cm-completionMatchedText': { textDecoration: 'none', fontWeight: '600' },
  '.cm-tooltip.cm-completionInfo': { padding: '8px 12px', maxWidth: '360px', overflow: 'auto', maxHeight: '240px' },
  '.cm-activeLine': { backgroundColor: 'var(--color-hover)' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': { backgroundColor: 'var(--selection) !important' },
  // The find bar floats over the text (editorFind.ts), so the panel itself takes no room.
  '.cm-panels': { backgroundColor: 'transparent', color: 'var(--color-foreground)', border: 'none', position: 'static' },
  '.cm-panels-top': { borderBottom: 'none' },
  '.cm-searchMatch': { backgroundColor: 'var(--color-selected)' },
})

/** How every editor of the app looks. */
export const editorLook: Extension = [syntaxHighlighting(colours), look]
