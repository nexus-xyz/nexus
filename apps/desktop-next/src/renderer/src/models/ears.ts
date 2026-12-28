import type { SpeechLine, SpeechNews, SpeechProblem } from '@shared/speech'
import { type Microphone, openMicrophone, problemOf } from '@/services/microphone'
import { platform } from '@/services/platform'
import { useMicrophone } from './microphone'
import { onScopeReset } from './scope'

// The microphone with the way to the speech service behind it. Dictation (features/dictation) and voice calls
// (features/voice) share it: one of them listens at a time. It loads on first use.

export { microphones, onMicrophones } from '@/services/microphone'

export type Heard =
  /** The microphone and the speech service are both there. */
  | { kind: 'open'; microphone: string }
  /** The chosen microphone is not connected. */
  | { kind: 'fell-back'; wanted: string; using: string }
  | { kind: 'words'; words: string }
  | { kind: 'turn'; words: string }
  /** About ten times a second. `levels`: of its parts, for a picture of the voice. */
  | { kind: 'level'; level: number; levels: readonly number[] }
  /** The last one. No problem: the service said that it is over. `lost`: it worked before. */
  | { kind: 'ended'; problem?: SpeechProblem; lost?: boolean }

export interface Ears {
  /** No more sound: the last words come, then `ended`. */
  finish(): void
  /** Ends it now. Nothing more comes. */
  close(): void
}

/** Lines that broke one after the other with nothing heard, before the ears give up. Gateway gives three tokens a minute. */
const MAX_DROPS = 2
/** A line that was there this long was good, also when nobody spoke. */
const GOOD_AFTER = 20_000

/** What ends the ears that are open now. */
let current: { taken(): void } | undefined

/**
 * Opens the microphone and the way to the speech service, at once: the first words are not lost. `lasting`: a call goes
 * on longer than one connection, which ends after five minutes, so the next one follows. `taken`: something else in this
 * window listens from now on.
 */
export function listen({ lasting = false, tell, taken }: { lasting?: boolean; tell(heard: Heard): void; taken(): void }): Ears {
  let microphone: Microphone | undefined
  let line: SpeechLine | undefined
  let over = false
  let finishing = false
  let opened = false
  let drops = 0
  /** The line is there now. */
  let ready = false

  const close = () => {
    if (over) return
    over = true
    microphone?.stop()
    line?.close()
    if (current === me) current = undefined
  }
  const end = (problem?: SpeechProblem) => {
    if (over) return
    close()
    tell({ kind: 'ended', ...(problem && { problem }), ...(opened && problem && { lost: true }) })
  }
  const start = () => {
    if (opened || !ready || !microphone) return
    opened = true
    tell({ kind: 'open', microphone: microphone.name })
    if (microphone.fellBack) tell({ kind: 'fell-back', wanted: useMicrophone.getState().chosen?.name ?? '', using: microphone.name })
  }
  const connect = () => {
    ready = false
    let since = Infinity
    line = undefined
    const tellNews = (news: SpeechNews) => {
      if (over) return
      if (news.kind === 'open') {
        ready = true
        since = Date.now()
        return start()
      }
      if (news.kind !== 'closed') return tell(news)
      if (!lasting || finishing) return end(news.over ? undefined : (news.problem ?? 'failed'))
      if (!opened) return end(news.problem ?? 'failed')
      drops = news.heard || Date.now() - since >= GOOD_AFTER ? 0 : drops + 1
      if (drops > MAX_DROPS || (news.problem && news.problem !== 'failed')) return end('failed')
      connect()
    }
    platform().speech(tellNews).then(
      (next) => {
        if (over) return next.close()
        line = next
        if (finishing) next.finish()
      },
      () => end('failed'),
    )
  }
  const me = { taken: () => (close(), taken()) }
  current?.taken()
  current = me

  openMicrophone(
    useMicrophone.getState().chosen,
    ({ sound, level, levels }) => {
      if (over || finishing) return
      // In a call, what is said while the next connection opens is old by the time it is there.
      if (ready || !opened) line?.send(sound)
      tell({ kind: 'level', level, levels })
    },
    () => end('no-microphone'),
  ).then(
    (got) => {
      microphone = got
      if (over || finishing) return got.stop()
      start()
    },
    (error: unknown) => end(problemOf(error)),
  )
  connect()

  return {
    finish() {
      if (over || finishing) return
      finishing = true
      microphone?.stop()
      line?.finish()
    },
    close,
  }
}

// Another person, or a sign-out: nobody of before listens.
onScopeReset((first) => !first && current?.taken())
