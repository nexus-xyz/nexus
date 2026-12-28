import { type Extension, RangeSet, RangeSetBuilder, StateEffect, StateField, type Text } from '@codemirror/state'
import { gutter, GutterMarker, type ViewUpdate, ViewPlugin } from '@codemirror/view'
import { differing } from '../lines'

// What changed against the last commit, beside the line numbers (GPUI file_view/git.rs).

export type Mark = 'added' | 'modified' | 'deleted'

export interface Compared {
  /** By line, from 1. */
  marks: { line: number; mark: Mark }[]
  /** The line of the last commit's file, from 0, that each line now is. -1: not committed. */
  was: number[]
}

/** A replaced part marks as many lines as both sides have; the rest are new, or gone. */
export function compare(was: string, now: string): Compared {
  // Other line ends are no change.
  const [a, b] = [was, now].map((text) => (text ? text.replaceAll('\r\n', '\n').split('\n') : [])) as [string[], string[]]
  const marks: Compared['marks'] = []
  const from: number[] = []
  let at = 0
  for (const { fromA, toA, fromB, toB } of differing(a, b)) {
    while (from.length < fromB) from.push(at++)
    at = toA
    const [old, fresh] = [toA - fromA, toB - fromB]
    for (let i = 0; i < fresh; i++) {
      marks.push({ line: fromB + i + 1, mark: i < old ? 'modified' : 'added' })
      from.push(-1)
    }
    // Lines that are gone show over the line that comes after them.
    if (old > fresh) marks.push({ line: Math.max(1, Math.min(toB + 1, b.length)), mark: 'deleted' })
  }
  while (from.length < b.length) from.push(at++)
  return { marks, was: from }
}

const LOOK: Record<Mark, string> = { added: 'h-full w-0.5 bg-success', modified: 'h-full w-0.5 bg-warning', deleted: 'absolute top-0 h-1 w-1.5 bg-destructive' }
const WORDS: Record<Mark, string> = { added: 'Added line', modified: 'Changed line', deleted: 'Lines were removed here' }

class Sign extends GutterMarker {
  constructor(readonly mark: Mark) {
    super()
  }
  override eq(other: Sign) {
    return other.mark === this.mark
  }
  override toDOM() {
    const dom = document.createElement('span')
    dom.className = `block ${LOOK[this.mark]}`
    dom.title = WORDS[this.mark]
    dom.dataset.mark = this.mark
    return dom
  }
}
const signs = { added: new Sign('added'), modified: new Sign('modified'), deleted: new Sign('deleted') }

const put = StateEffect.define<RangeSet<Sign>>()
const field = StateField.define<RangeSet<Sign>>({
  create: () => RangeSet.empty,
  update(had, tr) {
    for (const effect of tr.effects) if (effect.is(put)) return effect.value
    return tr.docChanged ? had.map(tr.changes) : had
  },
})

function setOf(doc: Text, marks: Compared['marks']) {
  const set = new RangeSetBuilder<Sign>()
  let last = 0
  for (const { line, mark } of marks) {
    if (line <= last || line > doc.lines) continue
    last = line
    set.add(doc.line(line).from, doc.line(line).from, signs[mark])
  }
  return set.finish()
}

/** The marks of a file whose last commit holds `was`. They follow the typing, and are worked out again a moment after it. */
export function gitMarks(was: string, tell: (compared: Compared | undefined) => void): Extension {
  return [
    field,
    gutter({ class: 'cm-git', markers: (view) => view.state.field(field), initialSpacer: () => signs.added }),
    ViewPlugin.define((view) => {
      let later: ReturnType<typeof setTimeout> | undefined
      const soon = (wait: number) => {
        clearTimeout(later)
        later = setTimeout(() => {
          const compared = compare(was, view.state.doc.toString())
          view.dispatch({ effects: put.of(setOf(view.state.doc, compared.marks)) })
          tell(compared)
        }, wait)
      }
      soon(0)
      return {
        update(update: ViewUpdate) {
          if (!update.docChanged) return
          // Who wrote the line under the cursor is not known until the lines are counted again.
          tell(undefined)
          soon(150)
        },
        destroy: () => clearTimeout(later),
      }
    }),
  ]
}
