import { useQuery } from '@tanstack/react-query'
import type { Bot, Run } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { navigate, useNavigation } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { samePerson, scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { notRun, type Refused } from './rules/runNow'
import { live } from './rules/runs'

// A person's bots as Gateway has them, and what a person does to one. Read by the clock only while the window is on
// screen (services/query.ts).

const LIVE = 15_000
const QUIET = 120_000
/** The list: an agent or another device makes bots too. */
const LIST = 60_000
/** What says how a bot is: a queued run waits behind the one that runs. */
const NEWEST = 5

export const botsQuery = () => ({ queryKey: ['bots'], queryFn: () => call('bots.list'), refetchInterval: LIST })
export const useBots = (enabled = true) => useQuery({ ...botsQuery(), enabled })

export const runsQuery = (bot: string) => ({
  queryKey: ['bot-runs', bot],
  queryFn: async () => (await call('bots.runs', { bot, limit: NEWEST })).runs,
  refetchInterval: ({ state }: { state: { data?: Run[] } }) => (state.data?.some(live) ? LIVE : QUIET),
})

/** One bot, from the list when it is there. `null`: it is gone. */
export const useBot = (id: string) =>
  useQuery({
    queryKey: ['bot', id],
    queryFn: () => call('bots.get', { bot: id }),
    initialData: () => queryClient.getQueryData<Bot[]>(['bots'])?.find((bot) => bot.id === id),
    // The list's copy shows at once and is read again.
    initialDataUpdatedAt: 0,
  })

/** What Gateway answered a call that failed. In the desktop app an error comes from the host process as plain data. */
export const answeredWith = (error: unknown) => (error as { status?: number } | null)?.status

/** Owners and admins may change the company's bots. */
export const useAdmin = () => {
  const { role } = useAccess()
  return role === 'owner' || role === 'admin'
}

/** Takes a bot as Gateway answered it, in the list and on its page. */
export function keep(bot: Bot) {
  // A list that was asked for before this change would put the old one back.
  const reading = queryClient.getQueryState(['bots'])?.fetchStatus === 'fetching'
  queryClient.setQueryData(['bot', bot.id], bot)
  queryClient.setQueryData<Bot[]>(['bots'], (all) => all && (all.some(({ id }) => id === bot.id) ? all.map((one) => (one.id === bot.id ? bot : one)) : [...all, bot]))
  if (reading) void queryClient.invalidateQueries({ queryKey: ['bots'] })
}
export const runsChanged = (bot: string) => void queryClient.invalidateQueries({ queryKey: ['bot-runs', bot] })

/** The bots that a call is under way for: their rows wait. */
export const useActing = scopedStore<Record<string, true | undefined>>(() => ({}))
export const useRenamingBot = scopedStore<{ bot?: string }>(() => ({}))

async function act(bot: Bot, title: string, run: () => Promise<Bot>) {
  if (useActing.getState()[bot.id]) return
  const same = samePerson()
  useActing.setState({ [bot.id]: true })
  try {
    const now = await run()
    if (same()) keep(now)
  } catch (error) {
    if (same()) failed(title)(error)
  } finally {
    if (same()) useActing.setState({ [bot.id]: undefined })
  }
}
export const renameBot = (bot: Bot, name: string) => act(bot, `Couldn't rename ${bot.name}`, () => call('bots.change', { bot: bot.id, change: { name } }))
export const pauseBot = (bot: Bot, paused: boolean) => act(bot, `Couldn't ${paused ? 'pause' : 'resume'} ${bot.name}`, () => call('bots.pause', { bot: bot.id, paused }))

/** One press, one run. It says that the run started only after Gateway's yes. `said`: who pays. */
export async function runNow(bot: Bot, said: string | undefined, started = 'Run started') {
  if (useActing.getState()[bot.id]) return
  const same = samePerson()
  useActing.setState({ [bot.id]: true })
  try {
    await call('bots.run', { bot: bot.id, key: crypto.randomUUID() })
    if (same()) notify(started, { tone: 'success', description: said })
  } catch (error) {
    if (!same()) return
    const [title, description] = notRun(bot, error as Refused)
    notify(title, { tone: 'error', description })
    // A pause or a delete by someone else is why it was refused, so the page says it too.
    void queryClient.invalidateQueries({ queryKey: ['bot', bot.id] })
  } finally {
    if (same()) {
      useActing.setState({ [bot.id]: undefined })
      for (const key of ['bot-runs', 'bot-history', 'bot-chat']) void queryClient.invalidateQueries({ queryKey: [key, bot.id] })
    }
  }
}

/** Its row leaves at once, and is back where it was if Gateway refuses. */
export async function deleteBot(bot: Bot) {
  const same = samePerson()
  await queryClient.cancelQueries({ queryKey: ['bots'] })
  queryClient.setQueryData<Bot[]>(['bots'], (all) => all?.filter(({ id }) => id !== bot.id))
  try {
    await call('bots.delete', { bot: bot.id })
  } catch (error) {
    if (!same()) return
    keep(bot)
    return failed(`Couldn't delete ${bot.name}`)(error)
  }
  if (!same()) return
  const { route } = useNavigation.getState()
  if (route.name === 'bot' && route.params.bot === bot.id) navigate('home')
  for (const key of ['bot', 'bot-runs', 'bot-chat', 'bot-triggers', 'bot-history']) queryClient.removeQueries({ queryKey: [key, bot.id] })
  notify(`${bot.name} is deleted`, { tone: 'success' })
}

/** The app asks for the runs that wait for it. What it started shows at once, not at the next read by the clock. */
export const startBots = (chosen: boolean) =>
  void call('plans.startBots', { chosen }).then(() => {
    for (const key of ['bot-runs', 'bot-history', 'bot-chat']) void queryClient.invalidateQueries({ queryKey: [key] })
  }, failed("Couldn't start the bot's runs"))
