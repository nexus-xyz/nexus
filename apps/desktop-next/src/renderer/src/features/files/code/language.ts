import { acceptCompletion, autocompletion, type Completion, type CompletionContext, type CompletionResult, snippet } from '@codemirror/autocomplete'
import { type Extension, Prec, StateEffect, StateField, type Text } from '@codemirror/state'
import { Decoration, type DecorationSet, EditorView, hoverTooltip, keymap, type ViewUpdate, ViewPlugin } from '@codemirror/view'
import type { CodeEdit, CodePosition, CodeProblem, CodeRange, CodeTarget } from '@shared/contract/code'
import { call, on } from '@/services/platform'
import { proseOf } from './prose'

// What an installed language server knows about the open file: its problems, what a name is, where it comes from, what can
// follow, and how the file is formatted (GPUI file_view/language.rs). The host runs the server (src/host/code).

/** Changes go to the server together. A question sends them first. */
const TELL_MS = 80

export type ToolsState = { kind: 'none' } | { kind: 'off'; server: string } | { kind: 'on'; server: string; formats: boolean }

export function positionAt(doc: Text, offset: number): CodePosition {
  const line = doc.lineAt(offset)
  return { line: line.number - 1, character: offset - line.from }
}
/** Undefined: the text has no such place. */
export function offsetAt(doc: Text, { line, character }: CodePosition): number | undefined {
  // The end of the whole text, as the line after the last one.
  if (line === doc.lines && character === 0) return doc.length
  if (line < 0 || line >= doc.lines) return undefined
  const found = doc.line(line + 1)
  return Math.min(found.from + character, found.to)
}
function spanOf(doc: Text, range: CodeRange) {
  const from = offsetAt(doc, range.start)
  const to = offsetAt(doc, range.end)
  return from === undefined || to === undefined || from > to ? undefined : { from, to }
}

/** The changes of a formatter, for one step of undo. Null: they do not fit the text. */
export function changesOf(doc: Text, edits: readonly CodeEdit[]) {
  const spans = edits.map(({ range, text }) => ({ ...spanOf(doc, range), insert: text }))
  if (spans.some(({ from }) => from === undefined)) return null
  const sorted = (spans as { from: number; to: number; insert: string }[]).sort((a, b) => a.from - b.from || a.to - b.to)
  if (sorted.some(({ from }, at) => at > 0 && from < sorted[at - 1]!.to)) return null
  return sorted.filter(({ from, to, insert }) => doc.sliceString(from, to) !== insert)
}

/** `$1`, `${1:name}` and `$0` as CodeMirror writes them. */
export const template = (text: string) =>
  text
    .replace(/\$\{(\d+)\|((?:[^|\\,]|\\.)*)[^}]*\}/g, '${$1:$2}')
    .replace(/\\([$}\\])|\$(\d+)/g, (_all, plain?: string, at?: string) => (plain ? (plain === '$' ? '$' : `\\${plain}`) : at === '0' ? '${}' : `\${${at}}`))
    .replace(/\$\{0\}/g, '${}')

interface Marked {
  from: number
  to: number
  problem: CodeProblem
}
const LINE: Record<CodeProblem['severity'], string> = { error: 'decoration-destructive', warning: 'decoration-warning', info: 'decoration-info', hint: 'decoration-faint' }
const put = StateEffect.define<Marked[]>()
const problems = StateField.define<{ all: Marked[]; set: DecorationSet }>({
  create: () => ({ all: [], set: Decoration.none }),
  update(had, tr) {
    for (const effect of tr.effects)
      if (effect.is(put)) {
        const all = effect.value.sort((a, b) => a.from - b.from || a.to - b.to)
        const set = Decoration.set(all.filter(({ from, to }) => to > from).map(({ from, to, problem }) => Decoration.mark({ class: `underline decoration-wavy underline-offset-3 ${LINE[problem.severity]}`, attributes: { 'data-problem': problem.severity } }).range(from, to)), true)
        return { all, set }
      }
    if (!tr.docChanged) return had
    return { all: had.all.map((one) => ({ ...one, from: tr.changes.mapPos(one.from, 1), to: tr.changes.mapPos(one.to, -1) })).filter(({ from, to }) => to >= from), set: had.set.map(tr.changes) }
  },
  provide: (field) => EditorView.decorations.from(field, ({ set }) => set),
})

export interface Language {
  extension: Extension
  /** Formats the file, and says in words what came of it. Undefined: it did. */
  format(): Promise<string | undefined>
  /** Tells the server that the file is on the disk. */
  saved(text: string): void
}

export interface LanguageProps {
  place: string
  path: string
  onState(state: ToolsState): void
  onOpen(target: CodeTarget): void
}

const open = new Set<string>()
let ticking: ReturnType<typeof setInterval> | undefined
/** The host closes what no window names any more, such as after a crash of the page. */
function keepAlive() {
  ticking ??= setInterval(() => open.size && void call('code.keep', { docs: [...open] }).catch(() => {}), 30_000)
}

export function language({ place, path, onState, onOpen }: LanguageProps): Language {
  const doc = crypto.randomUUID()
  let view: EditorView | undefined
  let version = 1
  let told = 1
  let state: ToolsState = { kind: 'none' }
  let later: ReturnType<typeof setTimeout> | undefined
  const set = (next: ToolsState) => onState((state = next))

  const tell = () => {
    clearTimeout(later)
    if (!view || state.kind !== 'on' || told === version) return
    told = version
    void call('code.change', { doc, version, text: view.state.doc.toString() }).catch(() => {})
  }
  /** Asks about the text as it is now. An answer about another text is none. */
  const ask = async <T>(question: (version: number) => Promise<T>): Promise<T | undefined> => {
    if (state.kind !== 'on') return undefined
    tell()
    const about = version
    const answer = await question(about).catch(() => undefined)
    return about === version ? answer : undefined
  }

  const connection = ViewPlugin.define((made) => {
    view = made
    let over = false
    const stops = [
      on('code.problems', (report) => {
        if (report.doc !== doc || report.version !== version) return
        made.dispatch({ effects: put.of(report.problems.flatMap((problem) => (spanOf(made.state.doc, problem.range) ? [{ ...spanOf(made.state.doc, problem.range)!, problem }] : []))) })
      }),
      on('code.gone', ({ docs }) => {
        if (!docs.includes(doc)) return
        set({ kind: 'none' })
        setTimeout(() => over || made.dispatch({ effects: put.of([]) }))
      }),
    ]
    void call('code.open', { doc, place, path, text: made.state.doc.toString() }).then(
      (opened) => {
        if (over || !opened) return
        if ('off' in opened) return set({ kind: 'off', server: opened.server })
        open.add(doc)
        keepAlive()
        set({ kind: 'on', ...opened })
        // What was typed while the server started.
        tell()
      },
      () => {},
    )
    return {
      update(update: ViewUpdate) {
        if (!update.docChanged) return
        version++
        clearTimeout(later)
        later = setTimeout(tell, TELL_MS)
      },
      destroy() {
        over = true
        view = undefined
        clearTimeout(later)
        open.delete(doc)
        for (const stop of stops) stop()
        void call('code.close', { doc }).catch(() => {})
      },
    }
  })

  const complete = async (context: CompletionContext): Promise<CompletionResult | null> => {
    const typed = context.state.sliceDoc(context.pos - 1, context.pos)
    if (state.kind !== 'on' || (!context.explicit && !/[\p{L}\p{N}_.:>]/u.test(typed))) return null
    const text = context.state.doc
    const items = await ask((version) => call('code.complete', { doc, version, at: positionAt(text, context.pos), typed }))
    if (!items?.length || context.aborted) return null
    const word = context.matchBefore(/[\p{L}\p{N}_$]*/u)
    const from = word?.from ?? context.pos
    const options = items.flatMap((item): Completion[] => {
      const span = item.range ? spanOf(text, item.range) : { from, to: context.pos }
      if (!span) return []
      // The list has one start for all of them. One that begins earlier brings what it goes over.
      const lead = span.from <= from ? text.sliceString(span.from, from) : undefined
      if (lead === undefined || (lead && !item.insert.startsWith(lead))) return []
      const insert = item.insert.slice(lead.length)
      return [
        {
          label: item.filter && !item.label.startsWith(item.filter[0]!) ? item.filter : item.label,
          displayLabel: item.label,
          detail: item.detail,
          sortText: item.sort,
          type: item.kind,
          apply: item.snippet ? snippet(template(insert)) : insert,
          ...(item.info && { info: () => proseOf(item.info!) }),
        },
      ]
    })
    return options.length ? { from, options, validFor: /^[\p{L}\p{N}_$]*$/u } : null
  }

  const hover = hoverTooltip(async (view, pos) => {
    const here = view.state.field(problems).all.filter(({ from, to }) => from <= pos && pos <= to)
    const found = await ask((version) => call('code.hover', { doc, version, at: positionAt(view.state.doc, pos) }))
    if (!found && !here.length) return null
    const span = found?.range && spanOf(view.state.doc, found.range)
    return {
      pos: span?.from ?? here[0]?.from ?? pos,
      end: span?.to ?? here[0]?.to,
      above: true,
      create: () => {
        const dom = document.createElement('div')
        dom.className = 'selectable flex max-h-72 max-w-120 flex-col gap-2 overflow-auto px-3 py-2 font-sans text-sm text-foreground'
        for (const { problem } of here) {
          const line = document.createElement('p')
          line.className = `whitespace-pre-wrap ${problem.severity === 'error' ? 'text-destructive' : problem.severity === 'warning' ? 'text-warning' : 'text-muted-foreground'}`
          line.textContent = problem.source ? `${problem.message} (${problem.source})` : problem.message
          dom.append(line)
        }
        if (found) dom.append(proseOf(found.text))
        return { dom }
      },
    }
  }, { hideOnChange: true })

  const goTo = (view: EditorView, pos: number) => {
    void ask((version) => call('code.definition', { doc, version, at: positionAt(view.state.doc, pos) })).then((target) => target && onOpen(target))
    return true
  }

  return {
    extension: [
      connection,
      problems,
      hover,
      autocompletion({ override: [complete], icons: false, tooltipClass: () => 'floats rounded-control' }),
      Prec.high(keymap.of([{ key: 'Tab', run: acceptCompletion }, { key: 'F12', run: (view) => state.kind === 'on' && goTo(view, view.state.selection.main.head) }])),
      EditorView.domEventHandlers({
        mousedown(event, view) {
          if (state.kind !== 'on' || event.button !== 0 || !(/Mac/.test(navigator.userAgent) ? event.metaKey : event.ctrlKey)) return false
          const pos = view.posAtCoords({ x: event.clientX, y: event.clientY })
          if (pos === null) return false
          event.preventDefault()
          return goTo(view, pos)
        },
      }),
    ],
    async format() {
      if (state.kind !== 'on' || !view) return 'Formatting requires a connected language server.'
      tell()
      const about = version
      const { tabSize } = view.state
      let edits: CodeEdit[]
      try {
        edits = await call('code.format', { doc, version, tab: tabSize })
      } catch (error) {
        const words = (error as Error).message
        if (/timed out/.test(words)) return 'The language server timed out while formatting.'
        if (/text changed/.test(words)) return 'The buffer changed during formatting. Try again.'
        return /^(Formatting requires|This language server|The language server returned invalid)/.test(words) ? words : `Couldn't format the file. ${words}`
      }
      if (about !== version || !view) return 'The buffer changed during formatting. Try again.'
      const changes = changesOf(view.state.doc, edits)
      if (!changes) return 'The language server returned invalid formatting edits.'
      if (!changes.length) return 'Already formatted.'
      const top = view.scrollDOM.scrollTop
      view.dispatch({ changes, userEvent: 'input.format' })
      view.scrollDOM.scrollTop = top
      return undefined
    },
    saved(text) {
      if (state.kind !== 'on') return
      tell()
      void call('code.saved', { doc, text }).catch(() => {})
    },
  }
}
