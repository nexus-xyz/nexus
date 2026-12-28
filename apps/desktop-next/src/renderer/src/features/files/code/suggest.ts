import { type Extension, Prec, StateEffect, StateField, type Text } from '@codemirror/state'
import { Decoration, type DecorationSet, EditorView, keymap, type ViewUpdate, ViewPlugin, WidgetType } from '@codemirror/view'
import type { SuggestProblem } from '@shared/contract/code'
import { scopedStore } from '@/models/scope'
import { call } from '@/services/platform'

// The next words of code, in grey behind the cursor. Tab takes them. Off until the person turns it on for a project, and
// only while this window is open (GPUI file_view/completion.rs).

const WAIT_MS = 900
const RETRY_MS = 12_000
const [BEFORE, AFTER] = [4_096, 1_024]
const MOST = { bytes: 1_536, lines: 8 }

export const HINT = 'Suggest code in this project with your ChatGPT plan. Sends nearby code to Codex.'
export const PROBLEMS: Record<SuggestProblem, string> = {
  auth: 'Sign in to Codex with your ChatGPT plan to use AI suggestions.',
  missing: 'Install Codex on this computer to use AI suggestions.',
  policy: "Your organization doesn't allow agents on personal plans.",
  'policy-unknown': "Couldn't check whether your organization allows personal plans.",
  configuration: "Codex couldn't start for suggestions. Check its version and settings.",
  unavailable: "Codex on this computer didn't answer.",
}

type Mode = { on: boolean; checking?: boolean; problem?: SuggestProblem }
/** By project. */
export const useSuggest = scopedStore<Record<string, Mode | undefined>>(() => ({}))
const put = (project: string, mode: Mode) => useSuggest.setState({ [project]: mode })

export async function toggleSuggest(project: string) {
  const now = useSuggest.getState()[project]
  if (now?.on || now?.checking) return put(project, { on: false })
  const mine: Mode = { on: false, checking: true }
  put(project, mine)
  const problem = await call('code.suggestCheck').catch(() => 'unavailable' as const)
  if (useSuggest.getState()[project] === mine) put(project, problem ? { on: false, problem } : { on: true })
}

const SECRET = /^(\.env|\.env\..*|.*\.env|\.ssh|\.aws|\.gnupg|\.kube|\.docker|\.git|\.netrc|\.npmrc|\.pypirc|\.git-credentials|\.envrc|secrets|credentials|credentials\.json|service-account\.json|id_rsa|id_ed25519|.*\.(pem|key|p12|pfx|jks|keystore))$/i
/** Not a file that may hold a secret. */
export const maySend = (path: string) => !path.split(/[\\/]/).some((part) => SECRET.test(part))

const size = (text: string) => new TextEncoder().encode(text).length
/** The longest end, or start, of `text` in so many bytes, with no character cut. */
function within(text: string, bytes: number, end: boolean): string {
  let part = end ? text.slice(-bytes) : text.slice(0, bytes)
  for (let over = size(part) - bytes; over > 0; over = size(part) - bytes) {
    const cut = Math.max(1, Math.ceil(over / 3))
    part = end ? part.slice(cut) : part.slice(0, -cut)
  }
  return end ? part.replace(/^[\udc00-\udfff]/, '') : part.replace(/[\ud800-\udbff]$/, '')
}

export interface Around {
  prefix: string
  suffix: string
}
/** Undefined where Tab indents: at the start of a line. */
export function around(doc: Text, at: number): Around | undefined {
  const line = doc.lineAt(at)
  if (!doc.sliceString(line.from, at).trim()) return undefined
  return { prefix: within(doc.sliceString(Math.max(0, at - BEFORE), at), BEFORE, true), suffix: within(doc.sliceString(at, at + AFTER), AFTER, false) }
}

/** What of the model's answer goes in, if any. A closing sign that is there already does not come twice. */
export function insertion(answer: string | null, { suffix }: Around): string | undefined {
  let text: unknown
  try {
    text = (JSON.parse(answer ?? '') as { insert?: unknown }).insert
  } catch {
    return undefined
  }
  if (typeof text !== 'string' || size(text) > MOST.bytes || text.split('\n').length > MOST.lines || text.includes('\0')) return undefined
  const closers = /^[)\]}"'`]*/.exec(suffix)![0]
  let over = Math.min(closers.length, text.length)
  while (over > 0 && !text.endsWith(closers.slice(0, over))) over--
  const rest = text.slice(0, text.length - over).replaceAll('\r\n', '\n')
  return rest.trim() ? rest : undefined
}

class Ghost extends WidgetType {
  constructor(readonly text: string) {
    super()
  }
  override eq(other: Ghost) {
    return other.text === this.text
  }
  toDOM() {
    const dom = document.createElement('span')
    dom.className = 'whitespace-pre text-faint'
    dom.dataset.suggestion = ''
    dom.setAttribute('aria-hidden', 'true')
    dom.textContent = this.text
    return dom
  }
}

interface Shown {
  at: number
  text: string
}
const show = StateEffect.define<Shown | undefined>()
const shown = StateField.define<Shown | undefined>({
  create: () => undefined,
  update(had, tr) {
    for (const effect of tr.effects) if (effect.is(show)) return effect.value
    if (!had) return had
    // Typing what it says keeps the rest of it.
    if (tr.docChanged) {
      const { head } = tr.state.selection.main
      const typed = head > had.at ? tr.state.sliceDoc(had.at, head) : ''
      const grew = tr.state.doc.length - tr.startState.doc.length === typed.length
      return typed && grew && had.text.startsWith(typed) && had.text.length > typed.length ? { at: head, text: had.text.slice(typed.length) } : undefined
    }
    return tr.selection ? undefined : had
  },
  provide: (field) => EditorView.decorations.from(field, (one): DecorationSet => (one ? Decoration.set(Decoration.widget({ widget: new Ghost(one.text), side: 1 }).range(one.at)) : Decoration.none)),
})

export function suggestions(project: string, language: string): Extension {
  let rest = 0
  const asking = ViewPlugin.define((view) => {
    let later: ReturnType<typeof setTimeout> | undefined
    let turn = 0
    const ask = async () => {
      const mine = turn
      const { selection, doc, readOnly } = view.state
      const at = selection.main.head
      if (readOnly || !selection.main.empty || !view.hasFocus || view.state.field(shown) || Date.now() < rest) return
      const context = around(doc, at)
      if (!context) return
      const answer = await call('code.suggest', { language, ...context }).catch(() => ({ problem: 'unavailable' as const }))
      if (mine !== turn || !useSuggest.getState()[project]?.on) return
      if ('problem' in answer) {
        if (answer.problem === 'unavailable') rest = Date.now() + RETRY_MS
        else put(project, { on: false, problem: answer.problem })
        return
      }
      const text = insertion(answer.text, context)
      if (text) view.dispatch({ effects: show.of({ at, text }) })
    }
    return {
      update(update: ViewUpdate) {
        if (!update.docChanged && !update.selectionSet) return
        turn++
        clearTimeout(later)
        if (update.docChanged) later = setTimeout(() => void ask(), WAIT_MS)
      },
      destroy() {
        turn++
        clearTimeout(later)
      },
    }
  })
  return [
    shown,
    asking,
    Prec.highest(
      keymap.of([
        {
          key: 'Tab',
          run: (view) => {
            const one = view.state.field(shown)
            if (!one) return false
            view.dispatch({ changes: { from: one.at, insert: one.text }, selection: { anchor: one.at + one.text.length }, effects: show.of(undefined), userEvent: 'input.complete', scrollIntoView: true })
            return true
          },
        },
        { key: 'Escape', run: (view) => !!view.state.field(shown) && (view.dispatch({ effects: show.of(undefined) }), true) },
      ]),
    ),
  ]
}
