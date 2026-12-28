// The way to the speech-to-text service, for dictation and voice calls. Gateway gives a short-lived address with a
// token in it (`POST /v1/chat/voice-token`), and the sound goes straight there: Gateway never carries it.
//
// The address stays where the sign-in is: in the host process (src/host/speech.ts), or, on the web, in the platform
// layer. A page gets what was heard and nothing else (`SpeechNews`), and gives sound. The service takes 16 kHz mono
// 16-bit PCM and answers with `Turn` messages. A port of crates/nexus-desktop-services/src/dictation.rs.

/** What the service takes, a second. */
export const SPEECH_RATE = 16_000
/** Samples in one piece of sound, about 100 ms. */
export const SPEECH_CHUNK = 1_600
/** How long the last words may take after `finish`. */
export const FINISH_WAIT = 2_500
/** The most bytes of one piece, and of what waits for the connection: more is not a microphone. */
const MAX_PIECE = 64_000
const MAX_WAITING = 40

/** `unavailable`: this Nexus has no speech service, or the account may not use it. `busy`: too much for now, and later it works. */
export type SpeechProblem = 'denied' | 'no-microphone' | 'unavailable' | 'busy' | 'failed'

export type SpeechNews =
  | { kind: 'open' }
  /** The words of the turn being spoken, as they come. */
  | { kind: 'words'; words: string }
  /** A turn ended: its words, with their punctuation. */
  | { kind: 'turn'; words: string }
  /** The last one. `over`: the service ended the session, as it does after five minutes or after `finish`. `heard`: words came before that. */
  | { kind: 'closed'; over: boolean; heard: boolean; problem?: SpeechProblem }

export interface SpeechLine {
  /** One piece of sound. */
  send(sound: ArrayBuffer): void
  /** No more sound: the last words come, then `closed`. */
  finish(): void
  /** Ends it now. Nothing more comes. */
  close(): void
}

/** What a page sends over its port besides sound. */
export type SpeechAsk = 'finish' | 'close'

/** The page → the preload script, with one end of a port. */
export interface SpeechConnect {
  kind: 'nexus:speech-connect'
}
export const isSpeechConnect = (data: unknown): data is SpeechConnect => typeof data === 'object' && data !== null && (data as SpeechConnect).kind === 'nexus:speech-connect'

/** The part of a WebSocket that this needs. `ws` and the browser both have it. */
export interface SpeechSocket {
  binaryType: string
  readonly readyState: number
  onopen: ((event: never) => void) | null
  onmessage: ((event: { data: unknown }) => void) | null
  onclose: ((event: never) => void) | null
  onerror: ((event: never) => void) | null
  send(data: string | ArrayBuffer): void
  close(): void
}

/** What Gateway's answer or its refusal means. */
export function speechAddress(answer: unknown): string {
  const url = (answer as { url?: unknown } | null)?.url
  if (typeof url !== 'string' || !isSpeechAddress(url)) throw new Error('No address for speech.')
  return url
}
/** Sound goes over a protected connection only. A test's service is on this computer. */
function isSpeechAddress(text: string): boolean {
  if (!URL.canParse(text)) return false
  const { protocol, hostname } = new URL(text)
  return protocol === 'wss:' || (protocol === 'ws:' && /^(127\.0\.0\.1|localhost|\[::1\])$/.test(hostname))
}
/** Not a fault that another try repairs: 503 (no speech service), and what the account may not do. */
export const refusedFor = (error: unknown): SpeechProblem => {
  const status = Number((error as { status?: unknown } | null)?.status)
  return status === 429 ? 'busy' : [401, 402, 403, 404, 503].includes(status) ? 'unavailable' : 'failed'
}

/** What one message of the service says. */
function read(data: unknown): { kind: 'turn'; order: number | undefined; words: string } | { kind: 'words'; words: string } | { kind: 'over' } | undefined {
  if (typeof data !== 'string') return undefined
  let message: Record<string, unknown>
  try {
    message = (JSON.parse(data) ?? {}) as Record<string, unknown>
  } catch {
    return undefined
  }
  if (message.type === 'Termination') return { kind: 'over' }
  if (message.type !== 'Turn') return undefined
  const words = typeof message.transcript === 'string' ? message.transcript.trim() : ''
  // It is finished once it both ended and has its punctuation; before that it is the live words.
  if (message.end_of_turn !== true || message.turn_is_formatted !== true) return { kind: 'words', words }
  return { kind: 'turn', words, order: typeof message.turn_order === 'number' ? message.turn_order : undefined }
}

/** Opens one connection. `address` may fail: the news then say why, and never what the address was. */
export function speechLine(address: () => Promise<string>, open: (url: string) => SpeechSocket, tell: (news: SpeechNews) => void): SpeechLine {
  let socket: SpeechSocket | undefined
  let state: 'open' | 'finishing' | 'closed' = 'open'
  let ready = false
  let heard = false
  let last = -1
  let timer: ReturnType<typeof setTimeout> | undefined
  /** Sound from before the connection was there: the first words are not lost. */
  const waiting: ArrayBuffer[] = []

  const drop = () => {
    clearTimeout(timer)
    state = 'closed'
    waiting.length = 0
    if (!socket) return
    socket.onopen = socket.onmessage = socket.onclose = null
    // `ws` throws an error that nobody listens to.
    socket.onerror = () => {}
    socket.close()
  }
  const end = (over: boolean, problem?: SpeechProblem) => {
    if (state === 'closed') return
    drop()
    tell({ kind: 'closed', over, heard, ...(problem && { problem }) })
  }
  const terminate = () => {
    socket!.send(JSON.stringify({ type: 'Terminate' }))
    timer = setTimeout(() => end(true), FINISH_WAIT)
  }

  address().then(
    (url) => {
      if (state === 'closed') return
      try {
        socket = open(url)
      } catch {
        return end(false, 'failed')
      }
      socket.binaryType = 'arraybuffer'
      socket.onopen = () => {
        ready = true
        tell({ kind: 'open' })
        for (const sound of waiting.splice(0)) socket!.send(sound)
        if (state === 'finishing') terminate()
      }
      socket.onmessage = ({ data }) => {
        const said = read(data)
        if ((said?.kind === 'words' || said?.kind === 'turn') && said.words) heard = true
        if (said?.kind === 'over') return end(true)
        if (said?.kind === 'words') return tell(said)
        if (said?.kind !== 'turn') return
        // Each turn once: the service may send it again.
        const order = said.order ?? last + 1
        if (order <= last) return
        last = order
        tell({ kind: 'turn', words: said.words })
      }
      socket.onerror = () => {}
      // After `finish` the words that are here are all there is.
      socket.onclose = () => (state === 'finishing' ? end(true) : end(false, 'failed'))
    },
    (error: unknown) => end(false, refusedFor(error)),
  )

  return {
    send(sound) {
      if (state !== 'open' || !(sound instanceof ArrayBuffer) || sound.byteLength === 0 || sound.byteLength > MAX_PIECE) return
      if (ready) return socket!.send(sound)
      waiting.push(sound)
      if (waiting.length > MAX_WAITING) waiting.shift()
    },
    finish() {
      if (state !== 'open') return
      state = 'finishing'
      if (ready) terminate()
      else timer = setTimeout(() => end(true), FINISH_WAIT)
    },
    close: drop,
  }
}
