import { createHash } from 'node:crypto'
import { expect, test } from 'vitest'
import { pilotBoard } from './boardTarget'
import { boardUrl } from './rest/board'

const built = { version: '1.2.0-beta.3', origin: 'https://board-example.prod.factory.nexus.xyz', orgSha256: createHash('sha256').update('org_pilot').digest('hex') }
const gateway = 'https://api.nexus.inc'

test('only a beta, on production, for the pilot organization, over its own address', async () => {
  expect(await pilotBoard(built, gateway, 'org_pilot')).toBe('https://board-example.prod.factory.nexus.xyz/w/org_pilot')
  expect(await pilotBoard(built, gateway, 'org_other')).toBeUndefined()
  expect(await pilotBoard(built, 'https://staging.example', 'org_pilot')).toBeUndefined()
  expect(await pilotBoard({ ...built, version: '1.2.0' }, gateway, 'org_pilot')).toBeUndefined()
  for (const origin of ['http://board-example.prod.factory.nexus.xyz', 'https://prod.factory.nexus.xyz.evil.example', 'https://board-example.prod.factory.nexus.xyz/x', 'https://board-example.prod.factory.nexus.xyz:8443'])
    expect(await pilotBoard({ ...built, origin }, gateway, 'org_pilot')).toBeUndefined()
})

test('the pilot organization gets a board address that the app accepts, and others none', async () => {
  const org = 'org_pilot'
  const url = await pilotBoard(built, gateway, org)
  expect(url).toBe(`${built.origin}/w/${org}`)
  expect(boardUrl(gateway, org, url)).toBe(url)
  expect(await pilotBoard(built, gateway, 'org_third')).toBeUndefined()
  expect(await pilotBoard(built, 'https://gateway.example', org)).toBeUndefined()
})
