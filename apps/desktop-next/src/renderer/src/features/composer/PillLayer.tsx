import { type ReactNode, type RefObject, useEffect, useLayoutEffect, useRef } from 'react'
import { useArrangement, useSessionRow } from '@/models/sessions'
import { useDirectorySession } from '@/models/sessions/directory'
import { MentionDot, MentionFileIcon } from '@/ui'
import { directoryTone, standing } from '@/features/mentions'
import { copied, endOf, type Pill, pressed, snapped } from './pills'

// The words of the message box drawn again under it, with its pills. The box itself stays a textarea, so the caret,
// undo, input methods, paste and dictation are the browser's own; while it has pills its letters are clear and these
// show through. A pill only adds a ground: every letter keeps its width, and its mark stands where its "@" is. While
// the layer is there it also makes each pill one thing for the caret, Backspace and copy (pills.ts).

/** A session's dot says how it stands now, also on another computer. One this app does not know is grey. */
function SessionDot({ id }: { id: string }) {
  const row = useSessionRow(id)
  const seenAt = useArrangement((s) => s.seen[id])
  const elsewhere = useDirectorySession(id)
  return <MentionDot tone={row ? standing(row, seenAt).tone : directoryTone(elsewhere?.status)} />
}

/** The box's own letters while the layer is drawn: clear, but for its caret and what is selected. After the layer
 *  (`data-pills`), so that they win over the box's own colour. */
const CLEAR = ['[[data-pills]~&]:text-transparent', '[[data-pills]~&]:caret-foreground', '[[data-pills]~&]:selection:text-foreground']

const markOf = ({ mention }: Pill): ReactNode => (mention.kind === 'session' ? <SessionDot id={mention.id} /> : <MentionFileIcon folder={mention.kind === 'folder'} />)

/** `field`: the box. The layer has its inner size, without a scroll bar, and its padding and font, so that its lines
 *  break where the box's do, and it scrolls with it. While the layer is there (`data-pills`), the box's letters are clear
 *  (Composer.tsx). */
export function PillLayer({ shown, pills, field }: { shown: string; pills: readonly Pill[]; field: RefObject<HTMLTextAreaElement | null> }) {
  const layer = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const box = field.current
    const over = layer.current
    if (!box || !over) return
    const fit = () => {
      const { padding, font, letterSpacing } = getComputedStyle(box)
      Object.assign(over.style, { width: `${box.clientWidth}px`, height: `${box.clientHeight}px`, padding, font, letterSpacing })
      over.scrollTop = box.scrollTop
    }
    fit()
    const watch = new ResizeObserver(fit)
    watch.observe(box)
    box.addEventListener('scroll', fit)
    box.classList.add(...CLEAR)
    return () => {
      watch.disconnect()
      box.removeEventListener('scroll', fit)
      box.classList.remove(...CLEAR)
    }
  }, [field, shown])
  // The box's keys, selection and clipboard know its pills while they are there.
  const now = useRef(pills)
  useLayoutEffect(() => {
    now.current = pills
  })
  useEffect(() => {
    const box = field.current
    if (!box) return
    let composing = false
    let selected: [number, number] = [box.selectionStart, box.selectionEnd]
    const listen: { [Name in keyof HTMLElementEventMap]?: (e: HTMLElementEventMap[Name]) => void } = {
      keydown: (e) => void (!e.isComposing && pressed(e, box, now.current)),
      copy: (e) => copied(e, box, { shown: box.value, pills: now.current }, false),
      cut: (e) => copied(e, box, { shown: box.value, pills: now.current }, true),
      compositionstart: () => void (composing = true),
      compositionend: () => void (composing = false),
    }
    // A caret never stands inside a pill, and a selection holds a pill whole or not at all.
    const select = () => {
      if (document.activeElement !== box || composing) return
      const [start, end] = [box.selectionStart, box.selectionEnd]
      const [from, to] = snapped(now.current, start, end, selected)
      if (from !== start || to !== end) box.setSelectionRange(from, to, box.selectionDirection ?? undefined)
      selected = [from, to]
    }
    const all = Object.entries(listen) as [string, EventListener][]
    for (const [name, listener] of all) box.addEventListener(name, listener)
    document.addEventListener('selectionchange', select)
    return () => {
      for (const [name, listener] of all) box.removeEventListener(name, listener)
      document.removeEventListener('selectionchange', select)
    }
  }, [field])
  const parts: ReactNode[] = []
  let last = 0
  for (const pill of pills) {
    if (pill.at > last) parts.push(shown.slice(last, pill.at))
    parts.push(
      <span key={pill.at} data-mention className="rounded-full bg-selected ring-2 ring-selected">
        <span className="relative">
          <span className="invisible">@</span>
          <span className="absolute inset-0 flex items-center justify-center">{markOf(pill)}</span>
        </span>
        {pill.shown.slice(1)}
      </span>,
    )
    last = endOf(pill)
  }
  return (
    <div ref={layer} data-pills aria-hidden className="pointer-events-none absolute top-0 left-0 overflow-hidden break-words whitespace-pre-wrap text-foreground select-none">
      {parts}
      {shown.slice(last)}
      {/* A last empty line has a height too, as in the box. */}
      {'​'}
    </div>
  )
}
