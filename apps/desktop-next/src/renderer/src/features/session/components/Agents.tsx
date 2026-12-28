import { useEffect, useMemo, useState } from 'react'
import { ChevronLeft, MessageSquare, MessageSquarePlus, Pencil } from 'lucide-react'
import { FileLinks } from '@/features/files'
import { openSideChat, showBeside, useBeside } from '@/models/beside'
import { finishSession, readBeside, sendMessage, useLists, useLive, useSessionRow } from '@/models/sessions'
import { Button, Icon, IconButton, Spinner } from '@/ui'
import { age } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { now } from '@/services/core'
import { statusOf } from '../family'
import { useRenaming } from '../renaming'
import { Beside } from '../stored'
import { AgentFacts } from './AgentFacts'
import { Crew, CrewCommands } from './Crew'
import { useCrewTree } from './CrewPill'
import { Prompts } from './PromptCard'
import { Queue } from './Queue'
import { Title } from './SessionHeader'
import { SessionComposer } from './SessionComposer'
import { SessionLinks } from './SessionLinks'
import { Transcript, TranscriptSkeleton } from './Transcript'

const SHOWN_CHATS = 8

/** The pane of what works for a session: sub-agents, subsessions and side chats. */
export function Agents({ session }: { session: string }) {
  const shown = useBeside((s) => s.shown[session])
  return shown ? <SideChat session={session} chat={shown} /> : <Sections session={session} />
}

function Sections({ session }: { session: string }) {
  const root = useCrewTree(session, true)
  const listed = useSessionRow(session)?.details?.sideChats
  const beside = useLists((s) => s.beside)
  const chats = useMemo(() => [...new Set([...(listed ?? []).map(({ id }) => id), ...[...beside.values()].flatMap((one) => (one.parent === session ? [one.row.id] : []))])], [listed, beside, session])
  const [all, setAll] = useState(false)
  useEffect(() => {
    for (const id of chats) void readBeside(session, id)
  }, [session, chats])

  if (!root) return <Spinner className="m-auto mt-6" />
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="scroll-y flex min-h-0 flex-1 flex-col gap-4 p-3">
        <Crew session={session} root={root} />
        <CrewCommands session={session} />
        <section aria-label="Side chats" className="flex flex-col gap-1">
          <div className="flex items-center gap-2 px-3">
            <h3 className="flex-1 text-xs text-muted-foreground">Side chats</h3>
            <IconButton size="sm" icon={MessageSquarePlus} label="New side chat" onClick={() => void openSideChat(session)} />
          </div>
          {chats.length === 0 && <p className="px-3 text-xs text-faint">Ask about this session without adding to it.</p>}
          {(all ? chats : chats.slice(-SHOWN_CHATS)).map((id) => (
            <ChatLine key={id} session={session} chat={id} />
          ))}
          {chats.length > SHOWN_CHATS && (
            <Button size="sm" variant="ghost" className="self-start" aria-expanded={all} onClick={() => setAll(!all)}>
              {all ? 'Fewer side chats' : 'All side chats'}
            </Button>
          )}
        </section>
      </div>
      <AgentFacts session={session} />
    </div>
  )
}

function ChatLine({ session, chat }: { session: string; chat: string }) {
  const row = useSessionRow(chat)
  useTick(60_000)
  return (
    <button type="button" onClick={() => showBeside(session, chat)} className="focus-ring transition-state flex items-center gap-2 rounded-md px-3 py-1.5 text-left text-sm hover:bg-hover">
      <span className="min-w-0 flex-1 truncate text-foreground">{row?.title ?? 'Side chat'}</span>
      {row && <span className="text-xs text-faint">{statusOf(row).word}</span>}
      {row && <span className="shrink-0 text-xs text-faint tabular-nums">{age(Date.parse(row.updatedAt), now())}</span>}
    </button>
  )
}

/** A side chat before its first question. */
function NothingAsked({ chat }: { chat: string }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-4 text-center">
      <Icon icon={MessageSquare} size={20} className="text-faint" />
      <p className="text-sm font-medium text-foreground">Side chat</p>
      <p className="text-xs text-muted-foreground">Ask about this session. It can read files, but it can't change them or run commands.</p>
      <div className="flex flex-wrap justify-center gap-2 pt-1">
        {['Summarize the approach', 'Explain the latest change'].map((question) => (
          <Button key={question} size="sm" onClick={() => void sendMessage(chat, question)}>
            {question}
          </Button>
        ))}
      </div>
    </div>
  )
}

function SideChat({ session, chat }: { session: string; chat: string }) {
  const row = useSessionRow(chat)
  const loaded = useLive(chat, (s) => s.loaded)
  const answered = useLive(chat, (s) => s.turn === undefined && s.rows.some((r) => r.kind === 'text'))
  const fresh = useLive(chat, (s) => s.rows.length === 0 && s.from === 0 && s.turn === undefined)
  const renaming = useRenaming((s) => s === chat)
  const rename = () => useRenaming.setState(chat, true)
  const back = () => showBeside(session, undefined)
  useEffect(() => void readBeside(session, chat), [session, chat])
  if (!row) return <Spinner className="m-auto mt-6" />
  return (
    <div data-drop-zone className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 items-center gap-1 px-2 py-1">
        <IconButton icon={ChevronLeft} label="Back to all agents" size="sm" onClick={back} />
        <div className="flex min-w-0 flex-1 items-center gap-1">
          {renaming ? <Title session={chat} title={row.title} label="Side chat title" /> : <span className="truncate text-sm text-foreground" onDoubleClick={rename}>{row.title}</span>}
          {!renaming && <IconButton icon={Pencil} label="Rename the side chat" size="sm" onClick={rename} />}
        </div>
        <Button size="sm" variant="ghost" disabled={!answered} title="Send the latest answer to the main session, after its current work" onClick={() => void finishSession(chat, 'sendBack')}>
          Send to session
        </Button>
        <Button size="sm" variant="ghost" onClick={() => void finishSession(chat, 'close').then((ok) => ok && back())}>
          Close
        </Button>
      </div>
      {!loaded ? <TranscriptSkeleton /> : fresh ? <NothingAsked chat={chat} /> : (
        // What an answer here names opens beside the session: a side chat has no pane, and works in the same folder.
        <SessionLinks session={session}>
          <FileLinks session={session}>
            <Beside value={session}>
              <Transcript session={chat} />
            </Beside>
          </FileLinks>
        </SessionLinks>
      )}
      <div className="flex shrink-0 flex-col gap-2 px-2 pb-2">
        <Queue session={chat} />
        <Prompts session={chat} />
        <SessionComposer session={chat} />
      </div>
    </div>
  )
}
