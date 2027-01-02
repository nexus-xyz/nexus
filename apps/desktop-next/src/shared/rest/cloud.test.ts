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
  it('clones a sleeping machine into a new session', async () => {
    const posted: unknown[] = []
    const rest = {
      post: async (path: string, body: unknown) => {
        posted.push([path, body])
        return { sessionId: 'cs_2', machine: { id: 'cm_2', sessionId: 'cs_2', title: 'Try again', state: 'creating', managedBy: null } }
      },
    } as unknown as Rest
    const cloned = await cloud['cloud.clone']!({ machine: 'cm 1', title: 'Try again' }, rest)
    expect(cloned).toMatchObject({ session: 'cs_2', machine: { id: 'cm_2', session: 'cs_2', title: 'Try again', state: 'creating' } })
    await cloud['cloud.clone']!({ machine: 'cm_1' }, rest)
    expect(posted).toEqual([
      ['/v1/cloud/machines/cm%201/clone', { title: 'Try again' }],
      ['/v1/cloud/machines/cm_1/clone', {}],
    ])
  })
  it('says why a machine cannot be cloned', async () => {
    const refused = (status: number, code: string | null) => new GatewayError('No.', status, code, null)
    const { rest } = gateway({
      'POST /v1/cloud/machines/cm_1/clone': [refused(409, 'cloud_machine_running'), refused(410, 'cloud_machine_gone'), refused(409, 'cloud_clone_unsupported'), refused(405, null), refused(403, 'forbidden'), {}],
    })
    const clone = () => cloud['cloud.clone']!({ machine: 'cm_1' }, rest)
    await expect(clone()).rejects.toThrow('Put it to sleep first')
    await expect(clone()).rejects.toThrow('disk expired')
    await expect(clone()).rejects.toThrow("can't clone machines")
    await expect(clone()).rejects.toThrow("This Gateway can't clone machines yet")
    await expect(clone()).rejects.toMatchObject({ status: 403 })
    await expect(clone()).rejects.toThrow("didn't say which machine")
  })
})
