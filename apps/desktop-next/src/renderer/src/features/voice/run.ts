import { SPEECH_MAX } from '@shared/rest/voice'
import { sendBox } from '@/features/composer'
import { forPerson, questionsOf, receipt } from '@/features/session'
import { inSession } from '@/models/change'
import { readDraft, stash, writeDraft } from '@/models/drafts'
import { type Ears, type Heard, listen } from '@/models/ears'
import { fellBack } from '@/models/microphone'
import { useNavigation } from '@/models/navigation'
import { notify } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { answerPrompt } from '@/models/sessions/answers'
import { isStart, startNow, whenNamed } from '@/models/sessions/starts'
import { readBack } from '@/features/home'
import { knownSession, type LiveSession, liveNow, type Prompt, trySend } from '@/models/sessions'
import { call as ask } from '@/services/platform'
import { closeSound, loadSound, systemVoice } from '@/services/sound'
import { Call, type Command, REFUSED, type Timer } from './call'
import { type CardAnswer, LEFT } from './cards'
import { voiceLevel } from './level'
import { Notes } from './notes'
import { Progress } from './progress'
import { PLACE, Relay } from './relay'
import { Speaker } from './speaker'
import { type Place, useBoxes, useVoice, useVoiceSettings } from './state'
import { AnswerStream } from './stream'
import { summaryOf } from './summary'

// One call at a time: it does what ./call.ts says and tells it what came of it. A spoken turn goes to the session as a
// typed message does, and the session's rows are read for the answer (./relay.ts). After pane.rs of
// crates/nexus-desktop-voice and session_voice.rs of the GPUI app.

/** How often it looks how far the voice is. */
const LOOK = 33
/** A voice that tells neither its words nor its loudness still moves the ring, this often. */
const PULSE = 350
/** A voice may say that it is silent for a moment after it starts. */
const GRACE = 300
/** What a request asks can come a moment after the request. Later than this it is left for the screen. */
const HOLD = 1_500

export const UNSENT = "The message didn't reach the session. Say it again."
const WAITS = "The message hasn't reached the session yet. It's sent when the connection is back."

interface Run {
  call: Call
  place: Place
  speaker: Speaker
  notes: Notes
  progress: Progress
  ears?: Ears
  /** The turn whose answer is followed. No relay: its message is still on its way. */
  relaying?: { turn: number; relay?: Relay; stream: AnswerStream }
  /** Turns whose answers have not ended. */
  open: Set<number>
  /** One message at a time: the first may have to make the session. */
  sends: Promise<void>
  /** False once somebody else is signed in. */
  same(): boolean
  /** The new session is being made. */
  starting: boolean
  /** The words the voice had begun at the last look. */
  words?: number
  look?: ReturnType<typeof setInterval>
  timers: Map<Timer['kind'], ReturnType<typeof setTimeout>>
  /** The rows the steps were last read from. */
  read?: LiveSession['settled']
  /** Requests whose question is not here yet, and since when. */
  held: Map<string, number>
  let: (() => void)[]
}
let run: Run | undefined

// ---- The call and what it asks for

/** Changes the call, does what it asks for, and shows what came of it. */
function act(one: Run, change: (call: Call, now: number) => void) {
  const { call } = one
  const spoke = call.state === 'speaking'
  change(call, Date.now())
  for (let commands = call.takeCommands(); commands.length; commands = call.takeCommands()) for (const command of commands) obey(one, command)
  voiceLevel.now = call.takeLevel() ?? voiceLevel.now
  if (spoke || call.state === 'speaking') one.notes.voiced(Date.now())
  show(one)
}

function show(one: Run) {
  if (one !== run) return
  const { call, place } = one
  const { text: said, now: word } = call.caption()
  const next = { place, state: call.state, heard: call.heard, said, word, problem: call.problem, refused: call.problem === REFUSED, muted: call.muted }
  const was = useVoice.getState()
  if (word?.[0] === was.word?.[0] && word?.[1] === was.word?.[1]) next.word = was.word
  if ((Object.keys(next) as (keyof typeof next)[]).some((key) => next[key] !== was[key])) useVoice.setState(next, true)
}

function obey(one: Run, command: Command) {
  const { call, speaker } = one
  switch (command.do) {
    case 'open':
      one.ears?.close()
      one.ears = listen({ lasting: true, tell: (heard) => run === one && hear(one, command.opening, heard), taken: () => run === one && !call.muted && act(one, (call, now) => call.toggleMute(now)) })
      return
    case 'close':
      return one.ears?.close()
    case 'ask': {
      const now = Date.now()
      // "Say more" and "status" are for the call. The agent never hears them.
      const lines = one.notes.asked(command.words, now)
      if (lines) return call.answerHere(command.turn, lines, now)
      return relay(one, command.turn, command.words)
    }
    case 'speak':
      return speak(one, command.turn, command.text)
    case 'more':
      return speaker.more(command.text)
    case 'finish':
      return speaker.close()
    case 'hush':
      clearInterval(one.look)
      return speaker.stop()
    case 'later': {
      const { timer, ms } = command
      clearTimeout(one.timers.get(timer.kind))
      one.timers.set(timer.kind, setTimeout(() => act(one, (call, now) => call.fired(timer, now)), ms))
      return
    }
    case 'card':
      return void answerCard(one, command.turn, command.request, command.answer)
  }
}

// ---- The voice

function speak(one: Run, turn: number, text: string) {
  const { speaker } = one
  clearInterval(one.look)
  one.words = undefined
  speaker.speak(text)
  one.call.word(turn)
  const started = Date.now()
  let pulsed = started
  one.look = setInterval(() => {
    const now = Date.now()
    const speaks = speaker.speaking() || now - started < GRACE
    const { words, loudness } = speaker.progress()
    if (loudness !== undefined) voiceLevel.now = loudness
    if (words !== undefined && words !== one.words) {
      // The system's voice has no level: each word it starts moves the ring.
      const pulse = loudness === undefined && one.words !== undefined && words > one.words
      one.words = words
      act(one, (call) => (call.progress(turn, words), pulse && call.word(turn)))
    }
    if (!speaks) {
      clearInterval(one.look)
      return act(one, (call, now) => call.spoken(turn, now))
    }
    if (words === undefined && loudness === undefined && now - pulsed >= PULSE) {
      pulsed = now
      act(one, (call) => call.word(turn))
    }
  }, LOOK)
}

// ---- The ears

function hear(one: Run, opening: number, heard: Heard) {
  const { call, notes } = one
  switch (heard.kind) {
    case 'open':
      return act(one, (call, now) => call.earsOpened(opening, now))
    case 'fell-back':
      return notify(fellBack(heard.wanted, heard.using))
    case 'level':
      // Ten times a second: only a change of state goes further.
      return act(one, (call, now) => call.heardLevel(heard.level, now))
    case 'words':
      notes.heard(!!heard.words)
      return act(one, (call, now) => call.heardWords(heard.words, now))
    case 'turn': {
      notes.heard(false)
      if (!call.muted && (besideCard(one, heard.words) || status(one, heard.words))) return
      // "Read the rest" shares its words with the line that was just said: it is the person's, and not its echo.
      if (!call.muted && notes.offersMore(heard.words)) return act(one, (call, now) => call.typeWords(heard.words, now))
      return act(one, (call, now) => call.heardTurn(heard.words, now))
    }
    case 'ended':
      return act(one, (call) => (heard.lost || !heard.problem ? call.heardLost() : call.earsFailed(opening, heard.problem)))
  }
}

/** The person asks what the agent does while it works on their turn: it is said, and the agent is left alone. */
function status(one: Run, words: string): boolean {
  const turn = one.call.workingTurn()
  const line = turn === undefined ? undefined : one.notes.duringWork(words)
  if (line) act(one, (call) => call.note(turn!, line))
  return !!line
}

/** "Status" or "say more" while a card waits for its answer is never that answer. */
function besideCard(one: Run, words: string): boolean {
  const lines = one.call.cardWaits() ? one.notes.besideCard(words) : undefined
  if (lines) act(one, (call) => call.besideCard(lines))
  return !!lines
}

// ---- A turn on its way through the session

/** What streams can be the agent's thinking, except for the agent that sends that apart. */
const streams = (session: string) => knownSession(session)?.row.agent === 'claude'

function relay(one: Run, turn: number, words: string) {
  // The person went on: the answer before this one shows in the session, and is said no further.
  if (one.relaying) end(one, one.relaying.turn)
  one.relaying = { turn, stream: new AnswerStream(PLACE) }
  one.open.add(turn)
  one.sends = one.sends.then(() => send(one, turn, words)).catch(() => fail(one, turn, UNSENT))
}

/** `turn` is over without an answer to say. */
function end(one: Run, turn: number, problem?: string) {
  if (one.relaying?.turn === turn) one.relaying = undefined
  one.open.delete(turn)
  one.call.turnEnded(turn, problem ? { problem } : { say: '' }, Date.now())
}
const fail = (one: Run, turn: number, problem: string) => act(one, () => end(one, turn, problem))

async function send(one: Run, turn: number, words: string) {
  if (!one.same()) return
  // Said, and then the call ended: it is still the person's message.
  const follow = (session: string, since: number) => {
    if (one.relaying?.turn !== turn) return
    one.relaying.relay = new Relay(turn, since, streams(session))
  }
  const { session } = one.place
  if (!session) {
    const made = await startWith(one, words)
    if (!made) {
      fail(one, turn, "The session didn't start. Your message is in the message box.")
      // Its page has the words, and what helps.
      if (isStart(one.place.session)) hangUp()
      return
    }
    one.place = { draft: made, session: made }
    show(one)
    return follow(made, 0)
  }
  const since = Math.max(0, ...(liveNow(session)?.rows ?? []).map((row) => ('seq' in row && row.seq) || 0))
  follow(session, since)
  const how = await trySend(session, words, undefined, true)
  if (how !== 'sent') fail(one, turn, how === 'waits' ? WAITS : UNSENT)
}

const onScreen = () => {
  const { route } = useNavigation.getState()
  return route.name === 'session' ? (route.params as { session: string }).session : undefined
}
/** The first words of a call in New session start the session, as a press of Send does. */
async function startWith(one: Run, words: string): Promise<string | undefined> {
  const { draft } = one.place
  one.starting = true
  try {
    // What the person had typed there is one press away.
    stash(readDraft(draft))
    writeDraft(draft, words)
    await sendBox(draft)
    const id = onScreen()
    if (!id || !isStart(id)) return id
    // Its page is there, and no server has named it yet.
    one.place = { draft: id, session: id }
    show(one)
    const session = await whenNamed(id)
    // One that may run all the same stays as it is: the same words again could be a second session.
    if (session || onScreen() !== id || startNow(id)?.failed?.unsure) return session
    one.place = { draft }
    ;(await readBack()).giveBack(id)
    show(one)
    return undefined
  } finally {
    one.starting = false
  }
}

/** The session of the call changed. */
export function moved(live: LiveSession) {
  const one = run
  if (!one || one.call.ended) return
  if (live.settled !== one.read) {
    one.read = live.settled
    one.notes.read(one.progress.read(live.settled))
    const turn = one.call.workingTurn()
    const note = one.notes.due(turn !== undefined, Date.now())
    if (note) act(one, (call) => call.note(turn!, note))
  }
  const { relaying } = one
  if (!relaying?.relay) return
  const { turn } = relaying
  if (live.phase.kind === 'ended') return fail(one, turn, live.phase.error.message)
  const answer = relaying.relay.follow({ rows: live.rows, prompts: asked(one, live.prompts), atRest: !live.turn && live.queue.length === 0 && !live.rows.some((row) => row.kind === 'user' && row.sending) })
  if (!answer) return
  const said = relaying.stream.read(answer)
  if (said.end !== undefined) {
    one.notes.briefEnded(relaying.stream.takeRest())
    one.relaying = undefined
    one.open.delete(turn)
  }
  act(one, (call, now) => {
    for (const sentence of said.sentences) call.streamed(turn, sentence)
    if (call.answersCards) call.card(turn, said.card)
    else if (said.waiting) call.waits(turn, said.waiting)
    if (said.paused) call.paused(turn)
    if (said.end !== undefined) call.turnEnded(turn, { say: said.end }, now)
  })
}

/** The requests that are for the person. One whose question is not here yet waits a moment for it. */
function asked(one: Run, prompts: readonly Prompt[]): Prompt[] {
  return prompts.filter(forPerson).filter(({ ask, requestId }) => {
    if (ask) return true
    const since = one.held.get(requestId)
    if (since === undefined) {
      one.held.set(requestId, Date.now())
      const timer = setTimeout(() => run === one && one.place.session && moved(liveNow(one.place.session)!), HOLD)
      one.let.push(() => clearTimeout(timer))
    }
    return since !== undefined && Date.now() - since >= HOLD
  })
}

// ---- A card answered by voice

async function answerCard(one: Run, turn: number, request: string, answer: CardAnswer) {
  const { session } = one.place
  const open = () => (session ? liveNow(session)?.prompts.find(({ requestId }) => requestId === request) : undefined)
  const prompt = open()
  // Answered on the screen meanwhile.
  if (!prompt) return
  const left = () => run === one && open() && act(one, (call) => call.waits(turn, LEFT))
  if (answer.kind === 'allow') {
    const what = JSON.stringify(prompt.ask)
    if (answer.confirm && !(await ask('app.microphone.confirm').catch(() => false))) return left()
    // The finger took a while: only the same request, in a call that is still on, is what the person said yes to.
    if (run !== one || one.call.ended || !one.call.answersCards || JSON.stringify(open()?.ask) !== what) return left()
  }
  let error: string | undefined
  if (answer.kind === 'text') {
    const questions = questionsOf(prompt)
    const [question] = questions
    if (!question || questions.length > 1 || question.secret) return left()
    const said = answer.text.trim()
    const plain = (words: string) => words.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim()
    const answers = { [question.id]: [question.options.find(({ label }) => plain(label) === plain(said))?.label ?? said] }
    error = await answerPrompt(session!, request, 'allow', { answers, message: receipt(questions, answers) })
  } else error = await answerPrompt(session!, request, answer.kind)
  if (error) left()
}

// ---- What the person does

/** Opens a call at a message box. The microphone is asked for now, and only now. */
export function start(place: Place) {
  if (run) return
  const { notes: auto, cards } = useVoiceSettings.getState()
  const one: Run = {
    call: new Call(Date.now()),
    place,
    speaker: new Speaker(async (piece) => {
      const { audio, words } = await ask('voice.say', piece)
      return { sound: await loadSound(audio), words }
    }, systemVoice(), SPEECH_MAX),
    notes: new Notes(),
    progress: new Progress(),
    open: new Set(),
    sends: Promise.resolve(),
    same: samePerson(),
    starting: false,
    timers: new Map(),
    held: new Map(),
    let: [],
  }
  one.notes.auto = auto
  one.call.answersCards = cards
  void ask('app.microphone.touchId').then((has) => void (one.call.touchId = has), () => {})
  one.let.push(
    useVoiceSettings.subscribe(({ notes, cards }) => {
      one.notes.auto = notes
      one.call.answersCards = cards
    }),
    // A call in New session goes with its view: nothing there could take its words. A session's call goes on.
    useBoxes.subscribe(() => setTimeout(() => run === one && !one.place.session && !one.starting && !useBoxes.getState()[one.place.draft] && hangUp())),
  )
  run = one
  voiceLevel.now = 0
  act(one, (call) => call.start())
}

/** Ends the call. What was said stays in the session as a card. */
export function hangUp() {
  const one = run
  if (!one) return
  act(one, (call, now) => {
    call.end(now)
    for (const turn of one.open) call.turnEnded(turn, { say: '' }, now)
  })
  leave(one)
  const record = one.call.record()
  const summary = record && summaryOf(record)
  // The first message may still make the session.
  void one.sends.then(() => {
    const { session } = one.place
    // A server that does not keep such cards still has every message of the call.
    if (summary && session && one.same() && knownSession(session)) return inSession(session, 'addSessionCard', { card: { kind: 'voiceCall', ...summary } })
  }).catch(() => {})
}

function leave(one: Run) {
  if (run === one) run = undefined
  one.ears?.close()
  one.speaker.stop()
  clearInterval(one.look)
  for (const timer of one.timers.values()) clearTimeout(timer)
  for (const stop of one.let) stop()
  closeSound()
  useVoice.setState(useVoice.getInitialState(), true)
}
/** Another person, or another organization: the call is over, and nothing of it goes anywhere. */
useVoice.subscribe(({ place }) => {
  const one = run
  if (!one || place) return
  leave(one)
})

const now = (change: (one: Run) => void) => () => void (run && change(run))
export const toggleMute = now((one) => act(one, (call, now) => call.toggleMute(now)))
/** The person talks over Nexus. */
export const interrupt = now((one) => act(one, (call) => call.interrupt()))
export const retry = now((one) => act(one, (call) => call.retry()))
export function typeWords(words: string) {
  if (run && words.trim() && !status(run, words)) act(run, (call, now) => call.typeWords(words, now))
}
