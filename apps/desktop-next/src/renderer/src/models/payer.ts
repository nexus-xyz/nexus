import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { failed } from './notices'

let saving: Promise<unknown> | undefined

/** Who pays for this agent's next sessions, until the person says otherwise. Kept with the account, for each agent. */
export function keepPayer(agent: string, route: 'gateway' | 'subscription') {
  const saved = call('agents.route', { agent, route }).then(() => Promise.all([queryClient.invalidateQueries({ queryKey: ['agents-access'] }), queryClient.invalidateQueries({ queryKey: ['start'] })]))
  const all = (saving = Promise.all([saving, saved]))
  const over = () => {
    if (saving === all) saving = undefined
  }
  all.then(over, over)
  return saved.catch(failed("Couldn't change the billing"))
}

/** Before a start: a pick that is still on its way counts, and a refused one starts nothing. True: there was one, so what the page showed before it is old. */
export async function payerPicked(): Promise<boolean> {
  if (!saving) return false
  await saving
  return true
}
