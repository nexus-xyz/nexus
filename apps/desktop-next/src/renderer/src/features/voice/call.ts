import type { SpeechProblem } from '@shared/speech'
import { isPhone } from '@/models/settings'
import { ANSWERED, APPROVED, ASK_AGAIN, type Card, type CardAnswer, CONFIRM, DENIED, LEFT, readBack, type Tier, tierOf, verbOf } from './cards'
import { currentWord, saidThrough, wordCount } from './reveal'
import { isEcho, repeats } from './spoken'

// The hands-free call, as rules only: the microphone stays open, each turn the person speaks goes to the session as a
// message, and Nexus says the answer as it streams. The person can talk over Nexus, mute, type, or end the call. Every
// place is a session here, so only its relayed turns are.
//
// It says what to do as `Command`s, and ./run.ts does it and reports back. Each answer, word and timer carries the turn
// or the timer it belongs to, so a late one changes nothing.
//
// Words said while the agent works are a steer, never dropped: they go to the session as the next message. With "Answer
// cards by voice" on, a card is read back, and only the next turn heard after the read-back was said in full answers it,
// bound to that card's request.

export type VoiceState = 'ready' | 'listening' | 'thinking' | 'speaking' | 'interrupted' | 'needs-you' | 'cant-hear' | 'muted' | 'poor' | 'ended'

/** The one word under the mark. */
export const WORDS: Record<VoiceState, string> = {
  ready: 'Ready',
  listening: 'Listening',
  thinking: 'Thinking',
  speaking: 'Speaking',
  interrupted: 'Interrupted',
  'needs-you': 'Needs input',
  'cant-hear': "Can't hear you",
  muted: 'Muted',
  poor: 'Poor connection',
  ended: 'Ended',
}

/** Interrupted, the mark settles this long, then it listens. */
export const YIELD = 600
/** The level each spoken word pulses to. */
export const WORD_LEVEL = 0.75
/** Under this is digital silence: a microphone that is off, not a quiet room. */
export const SILENCE_FLOOR = 0.002
export const CANT_HEAR = 6_000
export const RETRY = 5_000
/** For this long after the voice stops, what repeats the answer is its echo. */
export const ECHO_TAIL = 2_500
/** The turn that was open while Nexus spoke keeps the answer as its echo until it ends, but never longer than this. */
export const ECHO_TURN = 8_000

/** What Nexus says when it took words spoken while the agent works. It stays out of the record. */
export const STEERED = 'Got it.'
export const WEAK = 'Connection is weak.'
const TYPE = isPhone() ? 'Tap Type' : 'Click Type'
export const SILENT = `I can't hear you. Check your microphone, or ${isPhone() ? 'tap' : 'click'} Type.`
export const REFUSED = "Nexus can't use the microphone."
const deaf: Record<SpeechProblem, string> = {
  denied: REFUSED,
  'no-microphone': `No microphone found. ${TYPE} to continue.`,
  unavailable: `Voice isn't available here. ${TYPE} to continue.`,
  busy: `Voice needs a short break. ${TYPE} to continue.`,
  failed: WEAK,
}

/** How a turn ended: what Nexus says last, or why there is no answer. */
export type Reply = { say: string } | { problem: string }

export type Timer = { kind: 'yield' | 'retry'; id: number }
export type Command =
  /** Open the microphone and the speech service; report back with `opening`. */
  | { do: 'open'; opening: number }
  | { do: 'close' }
  /** The person's words, as a message to the session. */
  | { do: 'ask'; turn: number; words: string }
  /** Start saying the text. More may follow until `finish`. */
  | { do: 'speak'; turn: number; text: string }
  | { do: 'more'; turn: number; text: string }
  | { do: 'finish'; turn: number }
  /** Stop the voice at once. */
  | { do: 'hush' }
  | { do: 'later'; timer: Timer; ms: number }
  /** Send `answer` to the card that waits. */
  | { do: 'card'; turn: number; request: string; answer: CardAnswer }

export interface VoiceTurn {
  who: 'you' | 'nexus'
  text: string
  at: number
}
export interface VoiceRecord {
  startedAt: number
  endedAt: number
  turns: VoiceTurn[]
}

interface Bound {
  request: string
  tier: Tier
  /** `reading`: its read-back is being said, so words heard now do not answer it. `listening`: it was said in full. */
  talk: 'reading' | 'listening' | 'screen' | 'answered'
  askedAgain: boolean
}

export class Call {
  state: VoiceState = 'ready'
  muted = false
  ended = false
  /** The person's words: live while they talk, then the last thing they said. */
  heard = ''
  /** What Nexus says or said last: all of it given to the voice. */
  said = ''
  problem: string | undefined
  /** The level of a voice, 0 to 1, when it was set since the last look (`takeLevel`). */
  private level: number | undefined = 0
  /** "Answer cards by voice" is on. */
  #answersCards = false
  /** This computer can ask for a fingerprint. Without it, voice never approves what needs one. */
  touchId = false

  #needsYou = false
  #earsOpen = false
  #trouble: 'lost' | 'deaf' | 'silent' | undefined
  #turn = 0
  #opening = 0
  /** The answer the microphone may hear back. `quietAt`: when the voice stopped. `open`: the ears heard words of a turn while it could be heard, and that turn has not ended. */
  #echo: { quietAt?: number; open: boolean } | undefined
  #pending: string | undefined
  /** The turns whose answers have not ended. */
  #asking: number[] = []
  /** The voice's utterance takes more. */
  #streaming = false
  /** This turn's answer has been given to the voice. */
  #voiced = false
  /** The prose paused: the agent works on something else. */
  #paused = false
  /** What is said once the voice ends the utterance it closed. */
  #after: string[] = []
  /** The words of `said` before the utterance now. */
  #base = 0
  #card: Bound | undefined
  /** The words at the start of `said` that only say that a steer was heard. */
  #ackWords = 0
  #lastSound: number
  #timers = 0
  #yield: { id: number; turn: number } | undefined
  #retry: number | undefined
  #endedAt: number | undefined
  #turns: VoiceTurn[] = []
  #commands: Command[] = []
  /** The words of `said` that the voice has begun. Undefined: it cannot tell, and all of it shows. */
  #shown: number | undefined

  constructor(readonly startedAt: number) {
    this.#lastSound = startedAt
  }

  /** What to do now, in order. */
  takeCommands(): Command[] {
    const commands = this.#commands
    this.#commands = []
    return commands
  }

  takeLevel(): number | undefined {
    const { level } = this
    this.level = undefined
    return level
  }

  #set(next: VoiceState) {
    if (next === this.state) return
    this.state = next
    if (next !== 'listening' && next !== 'speaking') this.level = 0
  }

  /** Where the call rests between turns. */
  #rest(): VoiceState {
    if (this.muted) return 'muted'
    if (this.#trouble) return this.#trouble === 'lost' ? 'poor' : 'cant-hear'
    if (!this.#earsOpen) return 'ready'
    return this.#needsYou ? 'needs-you' : 'listening'
  }

  /** Rests, unless a turn is under way: those states settle by themselves. */
  #settle() {
    if (this.state !== 'thinking' && this.state !== 'speaking' && this.state !== 'interrupted') this.#set(this.#rest())
  }

  #later(kind: Timer['kind'], ms: number): number {
    const id = ++this.#timers
    this.#commands.push({ do: 'later', timer: { kind, id }, ms })
    return id
  }

  // ---- The ears

  get micOpen() {
    return this.#earsOpen
  }

  #closeEars() {
    this.#opening++
    this.#earsOpen = false
    this.#commands.push({ do: 'close' })
  }

  #lose() {
    this.#closeEars()
    this.#trouble = 'lost'
    this.problem = WEAK
    this.#settle()
    this.#retry = this.#later('retry', RETRY)
  }

  #listen() {
    this.#commands.push({ do: 'open', opening: ++this.#opening })
  }

  /** Opens the microphone: its permission is asked then, and only then. */
  start() {
    if (!this.ended) this.#listen()
  }

  earsOpened(opening: number, now: number) {
    if (opening !== this.#opening || this.ended) return
    this.#earsOpen = true
    this.#trouble = undefined
    this.#lastSound = now
    this.problem = undefined
    this.#settle()
  }

  earsFailed(opening: number, problem: SpeechProblem) {
    if (opening !== this.#opening || this.ended) return
    this.#earsOpen = false
    if (problem === 'failed') return this.#lose()
    this.#trouble = 'deaf'
    this.problem = deaf[problem]
    this.#settle()
  }

  /** The connection to the speech service broke and did not come back. */
  heardLost() {
    if (!this.ended && !this.muted && this.#earsOpen) this.#lose()
  }

  /** Tries the connection or the microphone again. */
  retry() {
    if (this.ended || this.muted) return
    if (!this.#earsOpen) return this.#listen()
    this.#trouble = undefined
    this.problem = undefined
    this.#settle()
  }

  // ---- A turn

  #answer(words: string, now: number) {
    const turn = ++this.#turn
    this.#echo = undefined
    this.#needsYou = false
    this.#turns.push({ who: 'you', text: words, at: now })
    this.heard = words
    this.said = ''
    this.#shown = undefined
    this.#streaming = false
    this.#voiced = false
    this.#paused = false
    this.#after = []
    this.#base = 0
    this.#ackWords = 0
    this.#card = undefined
    this.problem = undefined
    this.#set('thinking')
    this.#asking.push(turn)
    this.#commands.push({ do: 'ask', turn, words })
  }

  /** Words said or typed while the agent works. Spoken ones are answered with `STEERED`, so the person knows they were heard. */
  #steer(words: string, typed: boolean, now: number) {
    this.#keepSaid()
    this.#answer(words, now)
    if (typed) return
    this.#utter(this.#turn, STEERED)
    this.#close(this.#turn)
    this.#ackWords = wordCount(STEERED)
  }

  /** The start of `said`, without the acknowledgement it starts with. */
  #withoutAck(text: string): string {
    if (this.#ackWords === 0) return text
    return wordCount(text) < this.#ackWords ? '' : text.slice(saidThrough(text, this.#ackWords).length).trimStart()
  }

  #keep(say: string, now: number) {
    if (say) this.#turns.push({ who: 'nexus', text: say, at: now })
  }

  /** A turn that is still under way, cut short: its record keeps what the voice said of it. */
  #keepSaid() {
    if (this.#voiced && this.#asking.includes(this.#turn)) this.#keep(this.#withoutAck(this.#spokenPart()), this.#turns.at(-1)?.at ?? this.startedAt)
  }

  /** A whole sentence of the answer, while the rest is still written. */
  streamed(turn: number, given: string) {
    const said = given.trim()
    if (this.ended || turn !== this.#turn || !said) return
    this.#paused = false
    if (this.#voiced && !this.#streaming) {
      // The voice still says what it closed: this follows once it ends.
      if (this.state === 'speaking') this.#after.push(said)
      else if ((this.state === 'thinking' || this.state === 'needs-you') && this.#asking.includes(turn)) {
        this.#needsYou = false
        this.#utter(turn, said)
      }
      return
    }
    if (this.state === 'thinking' && !this.#voiced) this.#utter(turn, said)
    else if (this.state === 'speaking' && this.#streaming) this.#more(turn, said)
  }

  /** Starts an utterance, after what the voice already said of this answer. */
  #utter(turn: number, text: string) {
    this.#base = wordCount(this.said)
    if (this.#base && this.#shown !== undefined) this.#shown = this.#base
    if (!this.#base) this.#shown = undefined
    this.said += `${this.said && ' '}${text}`
    this.#streaming = true
    this.#voiced = true
    this.#echo = { open: false }
    this.#set('speaking')
    this.#commands.push({ do: 'speak', turn, text })
  }

  #more(turn: number, text: string) {
    this.said += ` ${text}`
    this.#commands.push({ do: 'more', turn, text })
  }

  /** The voice ends once it said what it has. */
  #close(turn: number) {
    this.#streaming = false
    this.#commands.push({ do: 'finish', turn })
  }

  /** The agent works on something else: the voice ends what it says, and the call thinks until more comes. */
  paused(turn: number) {
    if (this.ended || turn !== this.#turn) return
    this.#paused = true
    if (this.state === 'speaking' && this.#streaming) this.#close(turn)
  }

  /** The turn waits on a card: `line` says so, once. Then the call rests on Needs you, and the person may speak. */
  waits(turn: number, line: string) {
    if (!this.ended && turn === this.#turn && line.trim()) this.#sayWaiting(turn, line.trim())
  }

  #sayWaiting(turn: number, line: string) {
    this.#needsYou = true
    if (this.state === 'speaking' && !this.#streaming) return void this.#after.push(line)
    if (this.state === 'speaking') this.#more(turn, line)
    else this.#utter(turn, line)
    this.#close(turn)
  }

  /** The turn ended in its session. */
  turnEnded(turn: number, reply: Reply, now: number) {
    this.#asking = this.#asking.filter((asked) => asked !== turn)
    if (this.ended || turn !== this.#turn) {
      if (this.ended && this.#asking.length === 0) this.#endedAt ??= now
      return
    }
    this.#paused = false
    this.#card = undefined
    const tail = 'say' in reply ? reply.say.trim() : ''
    if ('say' in reply) this.#needsYou = false
    else this.problem = reply.problem
    this.#keep([this.#withoutAck(this.said), ...this.#after, tail].filter(Boolean).join(' '), now)
    if (this.state === 'speaking') {
      if (!this.#streaming) return void (tail && this.#after.push(tail))
      if (tail) this.#more(turn, tail)
      return this.#close(turn)
    }
    if (!tail) return this.#set(this.#rest())
    this.#utter(turn, tail)
    this.#close(turn)
  }

  /** Whether `turn`'s answer is still waited for. */
  waitsFor = (turn: number) => this.#asking.includes(turn)

  // ---- The voice

  /** The voice has begun `words` words of its utterance. */
  progress(turn: number, words: number) {
    if (turn === this.#turn && this.state === 'speaking') this.#shown = this.#base + words
  }

  #spokenPart = () => (this.#shown === undefined ? this.said : saidThrough(this.said, this.#shown))

  /** What Nexus says, up to the word it says now, and where that word is. */
  caption(): { text: string; now?: [from: number, to: number] } {
    const now = this.state === 'speaking' && this.#shown ? currentWord(this.said, this.#shown) : undefined
    return { text: this.#spokenPart(), now }
  }

  /** The voice said a word. */
  word(turn: number) {
    if (turn === this.#turn && this.state === 'speaking') this.level = WORD_LEVEL
  }

  /** The voice finished its utterance, or stopped, or failed. */
  spoken(turn: number, now: number) {
    if (turn !== this.#turn || this.state !== 'speaking') return
    this.#streaming = false
    if (this.#shown !== undefined) this.#shown = wordCount(this.said)
    if (this.#echo) this.#echo.quietAt = now
    const open = this.#asking.includes(turn)
    if (this.#after.length) {
      const next = this.#after.join(' ')
      this.#after = []
      this.#utter(turn, next)
      if (!open || this.#paused || this.#needsYou) this.#close(turn)
      return
    }
    // The card's read-back was said in full: the next turn answers it.
    if (this.#card?.talk === 'reading') this.#card.talk = 'listening'
    this.#set(open && !this.#needsYou ? 'thinking' : this.#rest())
  }

  // ---- Cards

  get answersCards() {
    return this.#answersCards
  }
  set answersCards(on: boolean) {
    this.#answersCards = on
    if (!on) this.#card = undefined
  }

  /** The card the turn waits on now, or undefined once it was answered. A new one is read back once. */
  card(turn: number, card: Card | undefined) {
    if (!this.#answersCards || this.ended || turn !== this.#turn) return
    if (!card) return void (this.#card = undefined)
    if (this.#card?.request === card.request) return
    const tier = tierOf(card)
    this.#card = { request: card.request, tier, talk: tier.kind === 'screen' ? 'screen' : 'reading', askedAgain: false }
    this.#sayWaiting(turn, readBack(card, this.touchId))
  }

  /** The turn heard answers the card: a verb for an approval, any words for a question. An unclear one is asked again once. */
  #answerCard(words: string, now: number) {
    const card = this.#card!
    let line: string
    const send = (answer: CardAnswer, said: string) => {
      card.talk = 'answered'
      this.#needsYou = false
      this.#commands.push({ do: 'card', turn: this.#turn, request: card.request, answer })
      return said
    }
    const verb = verbOf(words)
    if (card.tier.kind === 'question') line = send({ kind: 'text', text: words }, ANSWERED)
    else if (verb === 'deny') line = send({ kind: 'deny' }, DENIED)
    else if (verb === 'approve' && card.tier.kind === 'voice') line = send({ kind: 'allow', confirm: false }, APPROVED)
    else if (verb === 'approve' && this.touchId) line = send({ kind: 'allow', confirm: true }, CONFIRM)
    else if (verb === 'unclear' && !card.askedAgain) {
      card.talk = 'reading'
      card.askedAgain = true
      line = ASK_AGAIN
    } else {
      card.talk = 'screen'
      line = LEFT
    }
    this.#turns.push({ who: 'you', text: words, at: now })
    this.heard = words
    this.problem = undefined
    this.#utter(this.#turn, line)
    this.#close(this.#turn)
  }

  // ---- What is heard

  /** Whether words heard with the voice stopped are the end of its answer, back through the microphone. */
  #lingers(words: string, now: number): boolean {
    const { quietAt, open } = this.#echo ?? {}
    if (quietAt === undefined) return false
    const since = now - quietAt
    return (since < ECHO_TAIL || (!!open && since < ECHO_TURN)) && repeats(words, this.#spokenPart())
  }

  /** The person talks over Nexus: it stops at once, settles, and listens. */
  interrupt() {
    if (this.ended || this.state !== 'speaking') return
    this.#keepSaid()
    this.#turn++
    // Words said over a card's read-back never answer it: it is left for the screen.
    this.#card = undefined
    this.#commands.push({ do: 'hush' })
    this.#streaming = false
    this.#after = []
    // What the person says now is theirs, even when it repeats the answer.
    this.#echo = undefined
    this.#set('interrupted')
    this.#yield = { id: this.#later('yield', YIELD), turn: this.#turn }
  }

  fired({ kind, id }: Timer, now: number) {
    if (kind === 'retry') {
      if (this.#retry !== id) return
      this.#retry = undefined
      if (!this.ended && !this.muted && this.#trouble === 'lost') this.retry()
      return
    }
    const mine = this.#yield
    if (mine?.id !== id) return
    this.#yield = undefined
    if (mine.turn !== this.#turn || this.ended) return
    const next = this.#pending
    this.#pending = undefined
    if (next === undefined) this.#set(this.#rest())
    else this.#answer(next, now)
  }

  #take(given: string, typed: boolean, now: number) {
    const words = given.trim()
    if (!words || this.ended) return
    if (!typed) {
      const echo = this.state !== 'speaking' && this.#lingers(words, now)
      // The ears' turn ended: the next one starts after the answer.
      if (this.#echo) this.#echo.open = false
      if (echo) return
    }
    if (this.cardWaits()) return this.#answerCard(words, now)
    if (this.state === 'speaking') {
      if (!typed && isEcho(words, this.#echo ? this.#spokenPart() : '')) return
      this.#pending = words
      return this.interrupt()
    }
    if (this.state === 'interrupted') this.#pending = words
    else if (this.state === 'thinking' && this.#asking.includes(this.#turn)) this.#steer(words, typed, now)
    else if (this.state !== 'thinking') this.#answer(words, now)
  }

  typeWords(words: string, now: number) {
    this.#take(words, true, now)
  }

  /** The words of the turn being spoken, as they come. Nexus's own voice never shows as the person's. */
  heardWords(live: string, now: number) {
    if (this.ended || this.muted || !live.trim()) return
    if (this.#echo) {
      const { quietAt, open } = this.#echo
      const since = quietAt === undefined ? Infinity : now - quietAt
      if (this.state === 'speaking' || since < ECHO_TAIL || (open && since < ECHO_TURN)) this.#echo.open = true
    }
    if (this.state === 'speaking') {
      if (!isEcho(live, this.#echo ? this.#spokenPart() : '')) this.interrupt()
    } else if (this.state === 'listening' || this.state === 'needs-you' || this.state === 'interrupted') {
      if (this.#lingers(live, now)) return
      if (this.state === 'needs-you') this.#set('listening')
      this.heard = live
    }
  }

  /** A turn ended: what the person said, with its punctuation. */
  heardTurn(said: string, now: number) {
    if (!this.muted) this.#take(said, false, now)
  }

  /** The microphone's level, 0 to 1. */
  heardLevel(value: number, now: number) {
    if (this.ended || this.muted) return
    if (value > SILENCE_FLOOR) {
      this.#lastSound = now
      if (this.#trouble === 'silent') {
        this.#trouble = undefined
        this.problem = undefined
        this.#settle()
      }
    } else if (!this.#trouble && now - this.#lastSound > CANT_HEAR && (this.state === 'listening' || this.state === 'needs-you')) {
      this.#trouble = 'silent'
      this.problem = SILENT
      this.#settle()
    }
    if (this.state === 'listening') this.level = value
  }

  /** Muted, Nexus still finishes what it is saying. */
  toggleMute(now: number) {
    if (this.ended) return
    this.muted = !this.muted
    if (this.muted) {
      this.#closeEars()
      this.#retry = undefined
      this.#trouble = undefined
      this.problem = undefined
      return this.#settle()
    }
    this.#lastSound = now
    this.#settle()
    this.#listen()
  }

  end(now: number) {
    if (this.ended) return
    this.#keepSaid()
    this.ended = true
    this.#card = undefined
    this.#turn++
    this.#yield = undefined
    this.#retry = undefined
    this.#closeEars()
    if (this.state === 'speaking') this.#commands.push({ do: 'hush' })
    this.#streaming = false
    this.#after = []
    if (this.#asking.length === 0) this.#endedAt = now
    this.#set('ended')
  }

  /** Once it ended, and no answer is still coming. */
  record(): VoiceRecord | undefined {
    return this.#endedAt === undefined ? undefined : { startedAt: this.startedAt, endedAt: this.#endedAt, turns: [...this.#turns] }
  }

  // ---- What the call says itself (./notes.ts)

  /** The turn the agent works on while the call only thinks: the one moment a note may be said. */
  workingTurn = () => (!this.ended && this.state === 'thinking' && this.#asking.includes(this.#turn) ? this.#turn : undefined)

  /** Says one short sentence while the agent works. Never over the person, an answer or a card's line. */
  note(turn: number, line: string): boolean {
    if (!line.trim() || this.workingTurn() !== turn) return false
    this.#utter(turn, line.trim())
    this.#close(turn)
    return true
  }

  /** The next turn heard would answer the card. */
  cardWaits = () => this.#card?.talk === 'listening' && this.state !== 'speaking' && this.state !== 'interrupted'

  /** An aside heard while a card waits: it is answered, and the card still waits for its own. */
  besideCard(lines: readonly string[]): boolean {
    if (this.ended || !this.cardWaits()) return false
    if (lines.length) {
      this.#utter(this.#turn, lines.join(' '))
      this.#close(this.#turn)
    }
    return true
  }

  /** `turn` is answered here and not by the agent. */
  answerHere(turn: number, lines: readonly string[], now: number) {
    for (const line of lines) this.streamed(turn, line)
    this.turnEnded(turn, { say: '' }, now)
  }
}
