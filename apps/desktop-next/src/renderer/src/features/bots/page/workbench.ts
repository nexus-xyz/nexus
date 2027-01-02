import { useEffect } from 'react'
import type { Bot, Run } from '@shared/rest/bots'
import { hasMachine, knownSession, knowApart, useLists } from '@/models/sessions'
import { useSaysBotSession } from '@/models/workbench/place'
import { candidatesOf, workbenchSessionOf } from '../rules/workbench'
import { useChat } from './chatRuns'

const NO_RUNS: readonly Run[] = []
/** A session in this app's lists, with a machine: its files, terminals and git can be reached. */
const reaches = (session: string) => !!knownSession(session) && hasMachine(session)

/** The session that the bot's side pane and terminals look into, told to the window while its page is open. */
export function useBotWorkbench(bot: Bot): string | undefined {
  const { runs, talk, local } = useChat(bot)
  // Drawn again when the lists change: a session that arrives there gets its tools.
  const session = useLists(() => workbenchSessionOf(runs ?? NO_RUNS, talk, local, reaches))
  // A bot's one conversation is in no list: the server gives its row to who may see it.
  const first = candidatesOf(runs ?? NO_RUNS, talk, local)[0]
  const server = bot.runsOn === 'local' ? 'local' : 'cloud'
  useEffect(() => {
    if (!session && first) void knowApart(server, first)
  }, [session, first, server])
  useSaysBotSession(bot.id, session)
  return session
}
