import { afterAll, expect, test } from 'vitest'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { madeUpKey, signWith, statement as said, sum } from '../../scripts/release/statement.mjs'
import { keyOf, notSigned, signedBy, statement } from './signature'

// Made with minisign 0.12 (`-G -W`, then `-S -l`), so that this reads what a release makes, and not only our own copy of it.
const REAL = {
  publicHalf: 'dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXkgODkyMTU3QTI1RUZERTQ1MwpSV1JUNVAxZW9sY2hpVDlmVHV2bzg2d2lOZzZEMGgyVlhQL3BZb0QzU1JBZThEVmdteUlLRDhlVgo=',
  signature:
    'dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIG1pbmlzaWduIHNlY3JldCBrZXkKUldSVDVQMWVvbGNoaVZoK1czOFBkTkRwWEFUdGRPS3ZOci91L21oTzhDUWxMd3crTDFhc21EdDJPTitQdUpOWjYxR1V2WXExVFEwYWhndEVCRHAyQTJ4c3JtT1JJOW5PTFFRPQp0cnVzdGVkIGNvbW1lbnQ6IG1hZGUgZm9yIGEgdGVzdApmejhTeHNlSmNTa2ZiNWUxeHFuYVdmV1g2RmVhZUFPTTBTclczdE5KWTQxNWtjM1c3R2Z1dGhkcWV4TW8rdlNNYkJ3U2dJWklObm1zeEFBd2h6MU5BZz09Cg==',
}

const folder = mkdtempSync(join(tmpdir(), 'nexus-signature-'))
afterAll(() => rmSync(folder, { recursive: true, force: true }))
const file = 'nexus-desktop-0.16.0-beta.2-windows-x86_64.exe'
const path = join(folder, file)
writeFileSync(path, 'the new app')
const ours = madeUpKey()

test("the release and the app read the same lines, and the installed app's keys are keys", () => {
  expect(statement('1', 'a', 'b')).toBe(said('1', 'a', 'b'))
  const keys = (name: string) => readFileSync(join('build', name), 'utf8').split('\n').filter((line) => line && !line.startsWith('#'))
  expect(keys('updater-keys.txt').map((line) => keyOf(line)?.id.length)).toEqual([16, 16])
  expect(keys('updater-keys-stable.txt').map((line) => keyOf(line)?.id.length)).toEqual([16])
})

test('it reads what minisign writes', () => {
  expect(signedBy([REAL.publicHalf], statement('1', 'a', 'b'), REAL.signature)).toBe(true)
  expect(signedBy([REAL.publicHalf], statement('2', 'a', 'b'), REAL.signature)).toBe(false)
})

test('only exactly what we signed may be installed', async () => {
  const sha512 = await sum(path, 'sha512', 'base64')
  const row = (signature?: string, more = {}) => [{ url: 'other.deb', sha512: 'x' }, { url: `../0.16.0-beta.2/${file}`, sha512, signature, ...more }]
  const good = signWith(ours.secret, statement('0.16.0-beta.2', file, sha512))
  const ask = (files: unknown[], version = '0.16.0-beta.2', keys = [ours.public], at = path) => notSigned(at, version, files, keys)
  expect(await ask(row(good))).toBeNull()
  expect(await ask(row(good), undefined, [madeUpKey().public, ours.public])).toBeNull()

  expect(await ask(row())).toMatch(/no signature/)
  expect(await ask(row(good), undefined, [])).toMatch(/not ours/)
  expect(await ask(row(good), undefined, [madeUpKey().public])).toMatch(/not ours/)
  expect(await ask(row(signWith(madeUpKey().secret, statement('0.16.0-beta.2', file, sha512))))).toMatch(/not ours/)
  // An older version of ours, offered as a new one, and one file in the place of another.
  expect(await ask(row(good), '0.17.0')).toMatch(/not ours/)
  expect(await ask(row(good, { url: '../0.16.0-beta.2/other.exe' }))).toMatch(/not ours/)
  expect(await ask([{ url: file, sha512: 'x', signature: good }])).toMatch(/another file/)
  expect(await ask(row('!'))).toMatch(/not ours/)
  expect(await ask(row(good), undefined, undefined, `${path}.gone`)).toMatch(/could not be checked/)
  // The words beside the signature are signed too.
  const changed = Buffer.from(Buffer.from(good, 'base64').toString().replace('\ntrusted comment: made up', '\ntrusted comment: other')).toString('base64')
  expect(signedBy([ours.public], statement('0.16.0-beta.2', file, sha512), changed)).toBe(false)
})
