import { Suspense, useEffect, useRef, useState } from 'react'
import { core } from '@/services/core'
import { useEditing } from '../editing'
import { CloudModel } from '@/features/no-project'
import { NexusModelChip } from '@/features/nexus'
import { useQuery } from '@tanstack/react-query'
import { Chip, Composer, filesOf, notUploaded, sendBox, upload, useReturned } from '@/features/composer'
import { addToDraft, readDraft, useHolds } from '@/models/drafts'
import type { Enqueue } from '@/models/film/notesSend'
import { type Begun, compactSession, hasEnded, isStart, liveNow, lostNow, readBack, type Row, stopTurn, useIsSideChat, useLive, useServerOf, useSessionRow, useStart } from '@/models/sessions'
import { agentName } from '@/lib/format'
import { AgentMark, markOfModel } from '@/ui'
import { call } from '@/services/platform'
import { sendFirstThenLost, sendLost } from '../lost'
import { runOwn } from '../commands'
import { forPerson } from '../prompts'
import { useSendStop, whenConnected } from '../sendStop'
import { emptyEnter } from '../resume'
import { OwnAgentName } from './OwnAgentName'
import { SessionPickers } from './SessionPickers'
import { WorksOn } from './WorksOn'

/** The person's own messages. The box never reads the rows themselves: they change with every token. */
const mineIn = (rows: readonly Row[]) => rows.filter((row) => row.kind === 'user' && !row.from && !!row.text) as Extract<Row, { kind: 'user' }>[]

/** A chat's next message, as Gateway suggests it once an answer is there. Code sessions have none. */
function useSuggested(session: string, busy: boolean, last: number | undefined) {
  // Nexus brings its own, under the answer.
  const nexus = useServerOf(session) === 'nexus'
  const chat = useSessionRow(session)?.kind === 'chat' && !nexus
  return useQuery({
    queryKey: ['suggested', session, last],
    enabled: chat && !busy && last !== undefined,
    staleTime: Infinity,
    retry: false,
    queryFn: () => call('noProject.suggest', { session }),
  }).data
}

/** What it starts with, where the pickers stand once it runs. */
const StartLook = ({ start: { agent, model, look, chat } }: { start: Begun }) =>
  chat || !(look?.model || agent) ? null : (
    <Chip aria-disabled tabIndex={-1} className="pointer-events-none text-foreground!" mark={<AgentMark of={markOfModel(model, agent) ?? ''} size={15} />}>
      {look?.model ?? agentName(agent)}
      {look?.effort && <span className="ml-1.5 text-muted-foreground">{look.effort}</span>}
    </Chip>
  )

export function SessionComposer({ session }: { session: string }) {
  const busy = useLive(session, (s) => s.turn !== undefined)
  // A request is on screen: what is sent now cannot be read before it is answered.
  const asking = useLive(session, (s) => s.prompts.some(forPerson))
  const server = useServerOf(session)
  const beside = useIsSideChat(session)
  const limited = !!useSessionRow(session)?.limited
  const chat = useSessionRow(session)?.kind === 'chat'
  const state = useSessionRow(session)?.state
  const starting = state === 'starting'
  const nexus = server === 'nexus'
  const own = !!useSessionRow(session)?.customAgent
  const last = useLive(session, (s) => mineIn(s.settled).at(-1)?.seq)
  const suggestion = useSuggested(session, busy, last)
  const editing = useEditing((all) => all[session] !== undefined)
  const stopped = useSendStop(session)
  const returned = useReturned(session)
  const begun = useStart(session)
  const begins = isStart(session)
  // A message pressed while the service is still connecting waits in the box. Leaving the session drops the wait.
  const [connecting, setConnecting] = useState(false)
  const leave = useRef<AbortController>(undefined)
  useEffect(() => () => leave.current?.abort(), [session])

  // Enter while it starts: the message goes as soon as the session is there, unless the words change meanwhile.
  const [pressed, setPressed] = useState<string>()
  const waits = useHolds(session, pressed) && !begun?.failed
  useEffect(() => {
    if (pressed === undefined || (waits && begins)) return
    // Once its box is the session's.
    queueMicrotask(() => {
      setPressed(undefined)
      if (waits) void sendBox(session)
    })
  }, [pressed, waits, begins, session])

  function send(text: string, now: boolean, enqueue?: Enqueue) {
    if (!nexus && runOwn(session, text, beside)) return
    const compact = !own && /^\/compact(?:\s+([\s\S]+))?$/.exec(text)
    if (compact && filesOf(session).length === 0) return void compactSession(session, compact[1]).then((older) => older && addToDraft(session, text))
    const link = server && core(server)
    if (link && link.status().kind !== 'up') {
      const wait = (leave.current = new AbortController())
      setConnecting(true)
      return whenConnected(link, wait.signal).then((up) => {
        setConnecting(false)
        return up ? deliver(text, now, enqueue) : false
      })
    }
    return deliver(text, now, enqueue)
  }

  function deliver(text: string, now: boolean, enqueue?: Enqueue) {
    if (enqueue) {
      const waited = lostNow(session)
      const delivered = () => { if (waited.length) void sendLost(session, waited) }
      if (!filesOf(session).length) return enqueue(undefined, now, delivered)
      return upload(session, server!, session).then(async ({ files, sent }) => {
        const ok = await enqueue(files, now, delivered)
        if (ok) sent()
        return ok
      }, (error) => (notUploaded(error), false))
    }
    if (filesOf(session).length === 0) return void sendFirstThenLost(session, text, undefined, now)
    return upload(session, server!, session).then(
      ({ files, sent }) => {
        sendFirstThenLost(session, text, files, now)
        sent()
        return true
      },
      (error) => (notUploaded(error), false),
    )
  }

  const history = () => {
    // As far back as anybody presses the key.
    void readBack(session, ({ rows }) => mineIn(rows).length > 100)
    return mineIn(liveNow(session)?.rows ?? []).map(({ text }) => text)
  }
  return (
    <Composer nexus={nexus} cloud={server === 'cloud'} note={connecting ? 'Your message is sent once Nexus is connected.' : returned ? "This message wasn't sent." : undefined} draft={session} session={session} busy={busy} history={history} suggestion={busy ? undefined : (suggestion ?? undefined)} placeholder={beside ? 'Ask about this session…' : asking && !nexus ? 'The agent reads this after you answer above' : nexus ? 'Message Nexus' : starting ? 'Write your next message' : hasEnded(server, state) ? "This session didn't start" : busy ? 'Message the agent' : 'Reply to the agent'} onSend={send} where={begins || chat || nexus || own ? undefined : <WorksOn session={session} />} onEmptyEnter={(now) => emptyEnter(session, now, limited)} onStop={() => stopTurn(session)} onBlocked={() => begins && !begun?.failed && setPressed(readDraft(session))} blocked={begins || editing || !!stopped} why={begins ? (begun?.failed ? "This session hasn't started. What you write here is kept." : waits ? 'Your message goes as soon as the session has started.' : 'Your session is starting. You can send this in a moment.') : editing ? 'Finish or cancel the edit to write here' : stopped?.why}>
      {begins ? begun && <StartLook start={begun} /> : nexus ? <Suspense><NexusModelChip /></Suspense> : chat ? <CloudModel session={session} /> : own ? <OwnAgentName session={session} /> : <SessionPickers session={session} />}
    </Composer>
  )
}
