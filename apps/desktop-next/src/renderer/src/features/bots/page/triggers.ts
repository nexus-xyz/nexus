import { useQueries, useQuery } from '@tanstack/react-query'
import type { Trigger, TriggerRequest } from '@shared/rest/bots'
import { failed } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { type Known, upgradeOf, type Write } from '../rules/triggers'

// What wakes a bot, as Gateway keeps it.

export const triggersQuery = (bot: string) => ({ queryKey: ['bot-triggers', bot], queryFn: () => call('bots.triggers', { bot }) })
export const triggersChanged = (bot: string) => queryClient.invalidateQueries({ queryKey: ['bot-triggers', bot] })

export const useChannels = (on: boolean) => useQuery({ queryKey: ['bot-slack'], queryFn: () => call('bots.slackChannels'), enabled: on, staleTime: 300_000, retry: false })
export const useTeams = (on: boolean) => useQuery({ queryKey: ['bot-linear'], queryFn: () => call('bots.linearTeams'), enabled: on, staleTime: 300_000, retry: false })

/** The repositories of the projects a bot works in. */
export const useRepos = (projects: readonly string[]) =>
  useQueries({
    queries: projects.map((project) => ({ queryKey: ['project', project], queryFn: () => call('projects.get', { project }), retry: false, staleTime: 60_000 })),
    combine: (all) => [...new Set(all.flatMap(({ data }) => data?.repos.map(({ name }) => name) ?? []))],
  })

/** The names for what the triggers watch. Only what a trigger needs is read. */
export function useKnown(projects: readonly string[], triggers: readonly Pick<Trigger, 'kind'>[]): Known {
  const every = useRepos(projects)
  const channels = useChannels(triggers.some(({ kind }) => kind === 'slack')).data ?? []
  const teams = useTeams(triggers.some(({ kind }) => kind === 'linear')).data ?? []
  return { every, channels, teams }
}

/** One after the other: the first that fails stops the rest, and its error is thrown. The list is read again either way. */
export async function write(bot: string, writes: readonly Write[]) {
  try {
    for (const one of writes) {
      if (one.kind === 'put') await call('bots.setTrigger', { bot, id: one.id, trigger: one.trigger })
      else if (one.kind === 'post') await call('bots.addTrigger', { bot, trigger: one.trigger, key: crypto.randomUUID() })
      else await call('bots.removeTrigger', { bot, id: one.id })
    }
  } finally {
    await triggersChanged(bot)
  }
}

const upgraded = new Set<string>()
/** Triggers on GitHub in the shape of an older app never run: they are written again as they are meant, once for each bot. */
export async function upgrade(bot: string, triggers: readonly Trigger[]) {
  const writes = triggers.flatMap((trigger): Write[] => {
    const now = upgradeOf(trigger)
    if (!now || !('rewrite' in now)) return []
    const [first, ...more] = now.rewrite as [TriggerRequest, ...TriggerRequest[]]
    return [{ kind: 'put', id: trigger.id, trigger: first }, ...more.map((one): Write => ({ kind: 'post', trigger: one }))]
  })
  if (!writes.length || upgraded.has(bot)) return
  upgraded.add(bot)
  const same = samePerson()
  await write(bot, writes).catch((error) => same() && failed("Couldn't update an older trigger")(error))
}
