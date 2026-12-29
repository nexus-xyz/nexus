import type { Bot, Run, Trigger } from '@shared/rest/bots'
import type { Connection } from '@shared/rest/connections'
import { live } from './runs'

// How a new bot begins: it speaks first, and the answer is what it does. The server keeps the greeting with the bot, so it
// is the first line of the chat on every device, and it starts no machine and costs nothing.

export const greetingOf = (name: string) => `Hey, I'm ${name.trim()}. What do you want me to do?`

/** What to ask for, by the service that it needs. The last ones need none. */
const EXAMPLES: readonly (readonly [line: string, connector?: string])[] = [
  ['Summarize what happened in Slack today', 'slack'],
  ['Sort my open Linear issues by what matters most', 'linear'],
  ['Tell me which pull requests wait for me', 'github'],
  ['Follow the news about our competitors'],
  ['Help me write my weekly update'],
  ['Find good papers about a topic I give you'],
]
/** The same for a bot that sets itself up from what it is told: it can also do it by itself, at a time or when something happens. */
const BY_ITSELF: typeof EXAMPLES = [
  ['Every weekday at 9, sum up what I missed in Slack', 'slack'],
  ['Every Monday, list the Linear issues that are stuck', 'linear'],
  ['When a check fails on main, tell me what broke', 'github'],
  ['Every morning, tell me the news about our competitors'],
  ['Every Friday, help me write my weekly update'],
  ['Find good papers about a topic I give you'],
]
const SHOWN = 3

/** Only what works with the accounts that are connected. */
export const examplesFor = (accounts: readonly Pick<Connection, 'connector' | 'status'>[], byItself = false) =>
  (byItself ? BY_ITSELF : EXAMPLES).filter(([, needs]) => !needs || accounts.some(({ connector, status }) => connector === needs && status === 'active'))
    .slice(0, SHOWN)
    .map(([line, connector]) => ({ line, connector }))

/** Whether the bot asked what to do and has no answer yet. */
export const asksForJob = ({ greeting, job }: Pick<Bot, 'greeting' | 'job'>) => !!greeting && !job.trim()

/** Whether this message says what the bot is for. "Hi there" does not. */
export const isJob = (text: string) => text.trim().split(/\s+/).length > 2

/** The run that got the instructions, once it ended, of a bot that nothing starts by itself. Its answer may speak of "every Friday". */
export const waitsForTrigger = (bot: Pick<Bot, 'greeting' | 'job'>, runs: readonly Pick<Run, 'id' | 'message' | 'status'>[], triggers: readonly Pick<Trigger, 'kind'>[] | undefined) => {
  if (!bot.greeting || !bot.job.trim() || triggers?.length !== 0) return undefined
  const told = runs.find(({ message }) => message?.trim() === bot.job.trim())
  return told && !live(told) ? told.id : undefined
}
