import { expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import ownClouds from './ownClouds'
import { MACHINES_LEFT } from './ownClouds/calls'

const answering = (answer: () => Promise<unknown>) => {
  const sent: unknown[][] = []
  const rest = { get: (...all: unknown[]) => (sent.push(['get', ...all]), answer()), post: (...all: unknown[]) => (sent.push(['post', ...all]), answer()), put: (...all: unknown[]) => (sent.push(['put', ...all]), answer()), delete: (...all: unknown[]) => (sent.push(['delete', ...all]), answer()) } as unknown as Rest
  return { rest, sent }
}
const refused = (status: number, code: string | null = null) => () => Promise.reject(new GatewayError('no', status, code, null))

it('reads the boat.dev connection, and a broken one only while connected', async () => {
  const connection = { boatOrgId: 'org_b', boatOrgName: ' Acme ', scopes: [], connectedBy: 'usr_1', connectedAt: '2026-12-20T09:00:00Z' }
  const read = (answer: unknown) => ownClouds['ownClouds.boat']!(undefined, answering(async () => answer).rest)
  expect(await read({ configured: true, connection, broken: true })).toEqual({ connection: { orgName: 'Acme' }, broken: true })
  expect(await read({ configured: true, connection: null, broken: true })).toEqual({ connection: null, broken: false })
})

it('hides a cloud that this Gateway does not offer, or that the person may not see', async () => {
  for (const name of ['ownClouds.boat', 'ownClouds.daytona'] as const) {
    expect(await ownClouds[name]!(undefined, answering(async () => ({ configured: false, connected: false })).rest)).toBeNull()
    for (const answer of [refused(403, 'permission_denied'), refused(404), refused(405), refused(503, 'not_configured')]) expect(await ownClouds[name]!(undefined, answering(answer).rest)).toBeNull()
  }
})

it('keeps a Gateway that does not answer a failure, so the row can try again', async () => {
  for (const answer of [refused(503, 'gateway_unavailable'), refused(500), refused(0)]) await expect(ownClouds['ownClouds.daytona']!(undefined, answering(answer).rest)).rejects.toThrow('no')
})

it('starts the boat.dev connection at the address Gateway gives', async () => {
  const { rest, sent } = answering(async () => ({ connectId: 'bc_1', authorizeUrl: 'https://boat.example/a', expiresAt: '2026-12-28T10:00:00Z' }))
  expect(await ownClouds['ownClouds.connectBoat']!(undefined, rest)).toEqual({ url: 'https://boat.example/a' })
  expect(sent).toEqual([['post', '/v1/cloud/boat/connect', {}]])
  await expect(ownClouds['ownClouds.connectBoat']!(undefined, answering(async () => ({})).rest)).rejects.toThrow('no address')
})

it('connects Daytona with what was typed, without empty space or an empty region', async () => {
  const { rest, sent } = answering(async () => ({ configured: true, connected: true, image: 'img', region: null }))
  expect(await ownClouds['ownClouds.connectDaytona']!({ apiKey: ' key ', image: ' img ', region: ' ' }, rest)).toEqual({ connected: true, image: 'img', region: '' })
  expect(sent).toEqual([['put', '/v1/cloud/daytona', { apiKey: 'key', image: 'img' }]])
})

it('says why Daytona cannot be disconnected while its machines remain, and passes other refusals on', async () => {
  await expect(ownClouds['ownClouds.disconnectDaytona']!(undefined, answering(refused(409, 'daytona_machines_exist')).rest)).rejects.toThrow(MACHINES_LEFT)
  await expect(ownClouds['ownClouds.disconnectDaytona']!(undefined, answering(refused(403, 'permission_denied')).rest)).rejects.toThrow('no')
})
