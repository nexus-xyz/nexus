import { expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import ownClouds from './ownClouds'
import { machinesLeft } from './ownClouds/calls'

const answering = (answer: () => Promise<unknown>) => {
  const sent: unknown[][] = []
  const rest = { get: (...all: unknown[]) => (sent.push(['get', ...all]), answer()), post: (...all: unknown[]) => (sent.push(['post', ...all]), answer()), put: (...all: unknown[]) => (sent.push(['put', ...all]), answer()), delete: (...all: unknown[]) => (sent.push(['delete', ...all]), answer()) } as unknown as Rest
  return { rest, sent }
}
const refused = (status: number, code: string | null = null) => () => Promise.reject(new GatewayError('no', status, code, null))
const org = { scope: 'org' } as const
const me = { scope: 'me' } as const

it('reads the boat.dev connection, and a broken one only while connected', async () => {
  const connection = { boatOrgId: 'org_b', boatOrgName: ' Acme ', scopes: [], connectedBy: 'usr_1', connectedAt: '2026-12-20T09:00:00Z' }
  const read = (answer: unknown) => ownClouds['ownClouds.boat']!(org, answering(async () => answer).rest)
  expect(await read({ configured: true, connection, broken: true })).toEqual({ connection: { orgName: 'Acme' }, broken: true })
  expect(await read({ configured: true, connection: null, broken: true })).toEqual({ connection: null, broken: false })
})

it('hides a cloud that this Gateway does not offer, or that the person may not see', async () => {
  for (const name of ['ownClouds.boat', 'ownClouds.daytona'] as const)
    for (const scope of [org, me]) {
      expect(await ownClouds[name]!(scope, answering(async () => ({ configured: false, connected: false })).rest)).toBeNull()
      for (const answer of [refused(403, 'permission_denied'), refused(404), refused(405), refused(503, 'not_configured')]) expect(await ownClouds[name]!(scope, answering(answer).rest)).toBeNull()
    }
})

it('keeps a Gateway that does not answer a failure, so the row can try again', async () => {
  for (const answer of [refused(503, 'gateway_unavailable'), refused(500), refused(0)]) await expect(ownClouds['ownClouds.daytona']!(org, answering(answer).rest)).rejects.toThrow('no')
})

it('starts the boat.dev connection at the address Gateway gives', async () => {
  const { rest, sent } = answering(async () => ({ connectId: 'bc_1', authorizeUrl: 'https://boat.example/a', expiresAt: '2026-12-28T10:00:00Z' }))
  expect(await ownClouds['ownClouds.connectBoat']!(org, rest)).toEqual({ url: 'https://boat.example/a' })
  expect(await ownClouds['ownClouds.connectBoat']!(me, rest)).toEqual({ url: 'https://boat.example/a' })
  expect(sent).toEqual([
    ['post', '/v1/cloud/boat/connect', {}],
    ['post', '/v1/me/cloud/boat/connect', {}],
  ])
  await expect(ownClouds['ownClouds.connectBoat']!(org, answering(async () => ({})).rest)).rejects.toThrow('no address')
})

it('connects Daytona with what was typed, without empty space, an empty image or an empty region', async () => {
  const { rest, sent } = answering(async () => ({ configured: true, connected: true, image: 'img', region: null, imageStatus: 'building', imageError: null }))
  expect(await ownClouds['ownClouds.connectDaytona']!({ ...org, apiKey: ' key ', image: ' img ', region: ' ' }, rest)).toEqual({
    connected: true,
    image: 'img',
    region: '',
    imageStatus: 'building',
    imageError: '',
  })
  await ownClouds['ownClouds.connectDaytona']!({ ...me, apiKey: 'key', image: 'img' }, rest)
  await ownClouds['ownClouds.connectDaytona']!({ ...me, apiKey: 'key', image: ' ' }, rest)
  await ownClouds['ownClouds.connectDaytona']!({ ...org, apiKey: 'key' }, rest)
  expect(sent).toEqual([
    ['put', '/v1/cloud/daytona', { apiKey: 'key', image: 'img' }],
    ['put', '/v1/me/cloud/daytona', { apiKey: 'key', image: 'img' }],
    ['put', '/v1/me/cloud/daytona', { apiKey: 'key' }],
    ['put', '/v1/cloud/daytona', { apiKey: 'key' }],
  ])
})

it('says why Daytona cannot be disconnected while its machines remain, and passes other refusals on', async () => {
  await expect(ownClouds['ownClouds.disconnectDaytona']!(org, answering(refused(409, 'daytona_machines_exist')).rest)).rejects.toThrow(machinesLeft('org'))
  await expect(ownClouds['ownClouds.disconnectDaytona']!(me, answering(refused(409, 'daytona_machines_exist')).rest)).rejects.toThrow(machinesLeft('me'))
  await expect(ownClouds['ownClouds.disconnectDaytona']!(org, answering(refused(403, 'permission_denied')).rest)).rejects.toThrow('no')
})
