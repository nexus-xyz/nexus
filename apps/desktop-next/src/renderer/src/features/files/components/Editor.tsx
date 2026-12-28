import { useEffect, useRef } from 'react'
import { linesLabel } from '@/lib/excerpt'
import { useCursor } from '@/models/workbench/files'
import { addSelection, offerSelection } from '@/models/workbench/selection'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { bracketMatching, HighlightStyle, indentOnInput, syntaxHighlighting } from '@codemirror/language'
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search'
import { language } from '../code/languages'
import { editorFind } from './editorFind'
import { Compartment, EditorState, Prec, type Extension } from '@codemirror/state'
import { drawSelection, EditorView, highlightActiveLine, keymap, lineNumbers } from '@codemirror/view'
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

const WORDS = 'rs:rust ts:typescript mts:typescript cts:typescript tsx:tsx js:javascript mjs:javascript cjs:javascript jsx:jsx py:python pyi:python go:go java:java cs:csharp c:c h:c cc:cpp cpp:cpp hpp:cpp kt:kotlin rb:ruby swift:swift sh:shell bash:shell zsh:shell sql:sql css:css scss:css html:html htm:html svg:xml xml:xml json:json yml:yaml yaml:yaml toml:toml md:markdown'
const words = new Map(WORDS.split(' ').map((one) => one.split(':') as [string, string]))
/** The name of the file's language, or '' for plain text. */
export const languageWord = (path: string) => words.get(path.slice(path.lastIndexOf('.') + 1).toLowerCase()) ?? ''

/** The word after the fence when lines of this file go to the message box. */
const fenceWord = (path: string) => /\.([a-z0-9]{1,12})$/i.exec(path)?.[1]?.toLowerCase() ?? ''

/** The lines the selection touches, whole. A selection that ends at the start of a line leaves that line out. */
export function selectedLines({ doc, selection }: EditorState) {
  const { from, to, empty } = selection.main
  if (empty) return undefined
  const first = doc.lineAt(from)
  const end = doc.lineAt(to)
  const last = end.from === to && end.number > first.number ? doc.line(end.number - 1) : end
  return { from: first.number, to: last.number, text: doc.sliceString(first.from, last.to) }
}

export interface EditorProps {
  /** The session or project whose file it is. */
  place: string
  path: string
  /** What the editor shows. A new value from outside replaces it and keeps the place. */
  value: string
  readOnly?: boolean
  /** A line to go to, from 1. */
  line?: number
  onChange(value: string): void
  onSave(): void
  /** Where it was scrolled to before, and where it is now. */
  top?: number
  onScroll?(top: number): void
  /** What else the editor has for this file (../code). */
  extra?: Extension
  /** The line of the cursor, from 1. */
  onLine?(line: number): void
  onFormat?(): void
}
const NOTHING: Extension = []

export function Editor({ place, path, value, readOnly = false, line, top, extra = NOTHING, onChange, onSave, onScroll, onLine, onFormat }: EditorProps) {
  const host = useRef<HTMLDivElement>(null)
  const view = useRef<EditorView>(null)
  const latest = useRef({ onChange, onSave, onScroll, onLine, onFormat })
  const back = useRef(line ? undefined : top)
  const gate = useRef(new Compartment())
  const more = useRef(new Compartment())
  const start = useRef(value)
  useEffect(() => {
    latest.current = { onChange, onSave, onScroll, onLine, onFormat }
    start.current = value
  })

  useEffect(() => {
    const made = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: start.current,
        extensions: [
          more.current.of([]),
          lineNumbers(),
          history(),
          drawSelection(),
          indentOnInput(),
          bracketMatching(),
          highlightActiveLine(),
          highlightSelectionMatches(),
          editorFind,
          syntaxHighlighting(colours),
          look,
          language(path),
          gate.current.of([]),
          EditorView.contentAttributes.of({ 'aria-label': path }),
          // Before CodeMirror's own keys, which have others for the same press.
          Prec.highest(keymap.of([{ key: 'Ctrl-Shift-l', mac: 'Cmd-l', preventDefault: true, run: () => (addSelection(place), true) }])),
          keymap.of([{ key: 'Shift-Alt-f', preventDefault: true, run: () => (latest.current.onFormat?.(), true) }, { key: 'Mod-s', preventDefault: true, run: () => (latest.current.onSave(), true) }, indentWithTab, ...searchKeymap, ...historyKeymap, ...defaultKeymap]),
          EditorView.updateListener.of((update) => {
            if (update.selectionSet || update.docChanged) latest.current.onLine?.(update.state.doc.lineAt(update.state.selection.main.head).number)
            if (update.docChanged && !update.transactions.some((one) => one.isUserEvent('outside'))) latest.current.onChange(update.state.doc.toString())
          }),
        ],
      }),
    })
    view.current = made
    const { scrollDOM } = made
    const was = back.current
    // After the first measure, which knows how tall the lines are.
    if (was) made.requestMeasure({ read: () => null, write: () => void (scrollDOM.scrollTop = was) })
    const scrolled = () => latest.current.onScroll?.(scrollDOM.scrollTop)
    scrollDOM.addEventListener('scroll', scrolled, { passive: true })
    const withdraw = offerSelection({
      place,
      kind: 'code',
      focused: () => made.hasFocus,
      read: () => {
        const lines = selectedLines(made.state)
        return lines && { text: lines.text, label: linesLabel(path, lines.from, lines.to), language: fenceWord(path) }
      },
    })
    return () => {
      withdraw()
      scrollDOM.removeEventListener('scroll', scrolled)
      made.destroy()
      view.current = null
    }
  }, [place, path])

  useEffect(() => {
    view.current?.dispatch({ effects: gate.current.reconfigure([EditorState.readOnly.of(readOnly)]) })
  }, [path, readOnly])

  useEffect(() => {
    view.current?.dispatch({ effects: more.current.reconfigure(extra) })
  }, [place, path, extra])

  useEffect(() => {
    const now = view.current
    if (!now) return
    const had = now.state.doc.toString()
    if (had === value) return
    // Only the part that differs, so the cursor and the scroll stay.
    let from = 0
    while (from < had.length && had[from] === value[from]) from++
    let end = 0
    while (end < had.length - from && end < value.length - from && had[had.length - 1 - end] === value[value.length - 1 - end]) end++
    now.dispatch({ changes: { from, to: had.length - end, insert: value.slice(from, value.length - end) }, userEvent: 'outside' })
  }, [value])

  const asked = useCursor((s) => (s.path === path ? s.asked : -Infinity))
  useEffect(() => {
    if (performance.now() - asked > 5_000) return
    // After the dialog that asked has given the focus back.
    const later = setTimeout(() => {
      view.current?.focus()
      useCursor.setState({ asked: -Infinity })
    }, 80)
    return () => clearTimeout(later)
  }, [asked])

  useEffect(() => {
    const now = view.current
    if (!now || !line) return
    const at = now.state.doc.line(Math.min(line, now.state.doc.lines))
    now.dispatch({ selection: { anchor: at.from }, effects: EditorView.scrollIntoView(at.from, { y: 'center' }) })
  }, [path, line])

  return (
    <div
      ref={host}
      className="selectable relative h-full min-h-0 overflow-hidden"
      // Esc in the editor closes its find box. It must not reach the app, where it would stop the agent.
      onKeyDown={(e) => e.key === 'Escape' && e.stopPropagation()}
    />
  )
}
