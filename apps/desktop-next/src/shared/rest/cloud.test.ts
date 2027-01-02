import { describe, expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import cloud, { readMachines } from './cloud'

const no = (status: number) => new GatewayError('No.', status, null, null)
/** A Gateway that answers these paths, in turn. */
function gateway(answers: Record<string, unknown[]>) {
  const asked: string[] = []
  const one = (verb: string) => async (path: string) => {
    asked.push(`${verb} ${path}`)
    const next = answers[`${verb} ${path}`]?.shift()
    if (next === undefined) throw new Error(`${verb} ${path} wasn't expected`)
    if (next instanceof Error) throw next
    return next
  }
  return { asked, rest: { get: one('GET'), post: one('POST'), delete: one('DELETE') } as unknown as Rest }
}

describe('cloud machines', () => {
  it('reads what became of the session, and a Gateway that does not say', () => {
    const [told, untold] = readMachines({
      machines: [
        { id: 'cm_1', state: 'sleeping', sessionState: 'archived', sessionArchivedAt: '2026-12-21T07:00:00Z', restorableUntil: '2026-12-28T07:00:00Z' },
        { id: 'cm_2', state: 'ready' },
      ],
    })
    expect(told).toMatchObject({ sessionState: 'archived', sessionArchivedAt: Date.parse('2026-12-21T07:00:00Z'), restorableUntil: Date.parse('2026-12-28T07:00:00Z') })
    expect(untold).toMatchObject({ sessionState: undefined, sessionArchivedAt: undefined, restorableUntil: undefined })
  })
  it('deletes a machine, and one that is gone counts as deleted', async () => {
    const { rest, asked } = gateway({ 'DELETE /v1/cloud/machines/cm%201': [{}, no(404), no(403)] })
    const remove = () => cloud['cloud.delete']!({ machine: 'cm 1' }, rest)
    await remove()
    await remove()
    await expect(remove()).rejects.toMatchObject({ status: 403 })
    expect(asked).toHaveLength(3)
  })
})
