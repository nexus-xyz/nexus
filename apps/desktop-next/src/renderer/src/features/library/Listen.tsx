import { useEffect, useMemo } from 'react'
import { useShallow } from 'zustand/shallow'
import { readBeside, useLive, useWhole } from '@/models/sessions'
import { answersIn } from './answers'
import { type Asked, useAsked } from './asked'
import { answered } from './nexus'

const chatsOf = (all: Readonly<Record<string, Asked | undefined>>, wanted: (one: Asked) => boolean) => [...new Set(Object.values(all).flatMap((one) => (one?.chat && wanted(one) ? [one.chat] : [])))]

/** Reads the answers of a session's comments, also with the tab closed: a change then still goes to the session. It draws nothing. */
export function Waits({ session }: { session: string }) {
  const chats = useAsked(useShallow((all) => chatsOf(all, (one) => one.session === session && !one.done)))
  return chats.map((chat) => <Listen key={chat} session={session} chat={chat} />)
}

/** Reads the answers of a page's threads. */
export function Reads({ session, page }: { session: string; page: string }) {
  const chats = useAsked(useShallow((all) => chatsOf(all, (one) => one.session === session && one.page === page)))
  return chats.map((chat) => <Listen key={chat} session={session} chat={chat} />)
}

function Listen({ session, chat }: { session: string; chat: string }) {
  useEffect(() => void readBeside(session, chat), [session, chat])
  // An older comment is in an older part of the chat.
  useWhole(chat)
  const rows = useLive(chat, (live) => live.rows)
  const answers = useMemo(() => answersIn(rows), [rows])
  useEffect(() => {
    for (const [comment, answer] of answers) if (useAsked.getState()[comment]?.chat === chat) answered(comment, answer)
  }, [answers, chat])
  return null
}
