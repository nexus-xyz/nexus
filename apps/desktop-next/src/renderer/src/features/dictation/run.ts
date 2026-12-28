import type { SpeechProblem } from '@shared/speech'
import { onDraft } from '@/models/drafts'
import { type Ears, type Heard, listen } from '@/models/ears'
import { chooseMicrophone, type Device } from '@/models/microphone'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { busy, type DictationState, type Note, useDictation } from './state'
import { Wave } from './wave'
import { Dictated } from './words'

// One dictation at a time, into one field. The words go in as they are spoken and stay there to read over: nothing is
// sent. After the workspace's dictation of the GPUI app (apps/desktop/src/workspace/mic.rs).

const SILENT_AFTER = 4_000
/** A refusal that asks nothing of the person leaves the button by itself. */
const REFUSED_FOR = 8_000

export const SILENT = 'No sound from this microphone'
/** Why it stopped, and what the person can do about it. */
const PROBLEMS: Record<SpeechProblem, Note> = {
  denied: { words: "Nexus can't use the microphone", link: 'allow' },
  'no-microphone': { words: 'No microphone found', link: 'choose' },
  unavailable: { words: "Dictation isn't available here" },
  busy: { words: 'Dictation needs a short break. Try again in a few minutes.' },
  failed: { words: 'Dictation stopped. Try again.' },
}

interface Run {
  field: string
  area: HTMLTextAreaElement
  text: Dictated
  ears: Ears
  /** The person ended it, and the last words are on their way. */
  stopped: boolean
  /** The microphone gave a sound. */
  heard: boolean
  let(): void
}
let now: Run | undefined

const set = (change: Partial<DictationState>) => useDictation.setState(change)

/** The voice, drawn without React (./Listening). */
export const wave = new Wave()

/** Puts text in a field as typing does, so whoever owns the field hears of it. */
function type(area: HTMLTextAreaElement, text: string, caret: number) {
  // React keeps a setter of its own on the element, and would take this for no change.
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(area, text)
  area.setSelectionRange(caret, caret)
  area.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText' }))
}

/** Starts in `field`, whose box is `area`. What listened before ends: its words stay. */
export function start(field: string, area: HTMLTextAreaElement) {
  cancel()
  wave.clear()
  useDictation.setState({ field, phase: 'starting' }, true)
  // A field that was never in use has its caret at the start, and the words go after what is there.
  const caret = document.activeElement === area || area.selectionEnd > 0 ? area.selectionEnd : area.value.length
  area.focus()
  area.setSelectionRange(caret, caret)

  const run: Run = {
    field,
    area,
    text: new Dictated(area.value, caret),
    ears: listen({ tell: (heard) => run === now && hear(run, heard), taken: () => run === now && drop() }),
    stopped: false,
    heard: false,
    // Sent, or emptied from elsewhere: what the person still says is not for the next message.
    let: onDraft(field, (text) => !text && cancel(field)),
  }
  now = run
}

function hear(run: Run, heard: Heard) {
  // The field left the page with its view. Words would go out of sight.
  if (!run.area.isConnected || run.area.closest('[inert]')) return cancel()
  switch (heard.kind) {
    case 'open':
      if (run.stopped) return
      return set({ phase: 'listening', since: Date.now(), microphone: heard.microphone })
    // Which one listens is on the button, for who points at it.
    case 'fell-back':
      return
    case 'level':
      return run.stopped ? undefined : hearLevel(run, heard.level, heard.levels)
    case 'words':
    case 'turn': {
      const { area } = run
      const next = run.text.heard(heard.words, heard.kind === 'turn', area.value, area.selectionEnd, run.stopped)
      if (next) type(area, next.text, next.caret)
      return
    }
    case 'ended': {
      const shows = !run.stopped
      drop()
      // After a stop, a failure loses only the last words.
      if (heard.problem && shows) refuse(run.field, PROBLEMS[heard.problem])
    }
  }
}

function refuse(field: string, why: Note) {
  // One of its own, so that an earlier refusal's timer leaves it alone.
  const note = { ...why }
  useDictation.setState({ field, phase: 'refused', note }, true)
  if (!note.link) setTimeout(() => useDictation.getState().note === note && useDictation.setState({ phase: 'idle' }, true), REFUSED_FOR)
}

function hearLevel(run: Run, value: number, levels: readonly number[]) {
  wave.push(levels, performance.now())
  const { phase, since, note } = useDictation.getState()
  if (value > 0) {
    // A pause between words is not a silent microphone.
    if (!run.heard && note?.words === SILENT) set({ note: undefined })
    run.heard = true
  } else if (!run.heard && phase === 'listening' && Date.now() - since! >= SILENT_AFTER && note?.words !== SILENT) set({ note: { words: SILENT, link: 'choose' } })
}

function drop() {
  now?.let()
  now = undefined
  if (busy(useDictation.getState())) useDictation.setState({ phase: 'idle' }, true)
}

/** Stops listening. The button is back at once, and the last words still come, unless the person types meanwhile. */
export function stop() {
  if (!now || now.stopped) return
  now.stopped = true
  useDictation.setState({ phase: 'idle' }, true)
  now.ears.finish()
}

/** Ends it now, for `field` or for any: the words that are there stay, and none come later. */
export function cancel(field?: string) {
  if (!now || (field !== undefined && now.field !== field)) return
  const { ears } = now
  drop()
  ears.close()
}

export function choose(device: Device | undefined) {
  chooseMicrophone(device)
  // A note that asked for a microphone has its answer.
  const { note, phase } = useDictation.getState()
  if (note?.link === 'choose') set({ note: undefined, ...(phase === 'refused' && { phase: 'idle' }) })
}

/** The system's own page. `privacy`: which apps may use the microphone. */
export async function openSettings(page: 'sound' | 'privacy') {
  const opened = await call('app.microphone.settings', { page }).catch(() => false)
  if (!opened) notify(page === 'sound' ? "Nexus couldn't open the sound settings." : "Nexus couldn't open the system settings.")
}
