import { fresh, startNow, useStarts } from './starts'

/** The start is this session from now on, in every window. Another start of the same words that got no answer is it too. */
export function arriveAs(id: string, session: string) {
  const one = startNow(id)
  if (!one) return
  const key = one.sent && JSON.stringify(one.sent.args)
  const same = Object.entries(useStarts.getState()).flatMap(([other, its]) => (other !== id && key && its?.failed?.unsure && JSON.stringify(its.sent?.args) === key ? [[other, { ...its, session }] as const] : []))
  fresh.add(session)
  useStarts.putAll({ [id]: { ...one, session, spec: undefined }, ...Object.fromEntries(same) })
}
