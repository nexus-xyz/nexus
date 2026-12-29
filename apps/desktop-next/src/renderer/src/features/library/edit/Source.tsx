import { defaultKeymap, indentWithTab } from '@codemirror/commands'
import { bracketMatching, indentOnInput } from '@codemirror/language'
import { searchKeymap } from '@codemirror/search'
import { EditorState } from '@codemirror/state'
import { drawSelection, EditorView, highlightActiveLine, keymap } from '@codemirror/view'
import { useEffect, useRef } from 'react'
import { yCollab, yUndoManagerKeymap } from 'y-codemirror.next'
import type { editorParts } from '@/features/files'
import type { Draft } from './draft'

export type Parts = Awaited<ReturnType<typeof editorParts>>

/** The others in the text: a caret in their colour, with their name when you point at it. */
const people = EditorView.theme({
  '.cm-content': { padding: '20px 0' },
  '.cm-line': { padding: '0 16px' },
  // Two pixels are hard to point at.
  '.cm-ySelectionCaret::after': { content: '""', position: 'absolute', inset: '0 -6px' },
  '.cm-ySelectionInfo': { top: '-1.35em', padding: '0 4px', fontFamily: 'var(--font-sans)', fontSize: '10px', lineHeight: '14px', fontWeight: '500', color: 'var(--color-note-ink)' },
})

/** The text of the draft. A draft that started over is another `doc`, and gets another editor. */
export function Source({ draft, parts, end, onSave }: { draft: Draft; parts: Parts; end: string; onSave(): void }) {
  const host = useRef<HTMLDivElement>(null)
  const save = useRef(onSave)
  useEffect(() => void (save.current = onSave))
  const { doc, awareness } = draft
  const place = useRef<{ at: number; top: number; focus: boolean }>(undefined)
  useEffect(() => {
    const text = doc.getText('source')
    const now = text.toString()
    const was = place.current
    const view = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: now,
        selection: { anchor: Math.min(was?.at ?? 0, now.length) },
        extensions: [
          // Only \n ends a line, so a place in the editor is the same place in the draft.
          EditorState.lineSeparator.of('\n'),
          drawSelection(),
          indentOnInput(),
          bracketMatching(),
          highlightActiveLine(),
          EditorView.lineWrapping,
          parts.editorFind,
          parts.editorLook,
          people,
          // Two people type in it: what one typed is what the draft gets, with no tag that nobody typed.
          parts.language(`page.${end}`, { closes: false }),
          EditorView.contentAttributes.of({ 'aria-label': 'Page source' }),
          keymap.of([{ key: 'Mod-s', preventDefault: true, run: () => (save.current(), true) }, indentWithTab, ...yUndoManagerKeymap, ...searchKeymap, ...defaultKeymap]),
          yCollab(text, awareness),
        ],
      }),
    })
    if (was) view.requestMeasure({ read: () => null, write: () => void (view.scrollDOM.scrollTop = was.top) })
    if (!was || was.focus) view.focus()
    return () => {
      place.current = { at: view.state.selection.main.head, top: view.scrollDOM.scrollTop, focus: view.hasFocus }
      view.destroy()
    }
  }, [doc, awareness, parts, end])
  // Escape closes the find box. It must not reach the app, where it would stop the agent.
  return <div ref={host} className="selectable h-full min-h-0 overflow-hidden" onKeyDown={(event) => event.key === 'Escape' && event.stopPropagation()} />
}
