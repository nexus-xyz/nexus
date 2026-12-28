import { createHash } from 'node:crypto'
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { get, pick, stateOf, why } from '../scripts/get.mjs'

// `npm run get` against a `gh` of our own: nothing here asks GitHub.

const COMMIT = 'a'.repeat(40)
const exe = process.platform === 'win32' ? '.exe' : ''
const run = { id: 7, head_branch: 'main', repository_id: 1, head_repository_id: 1 }
const artifact = { id: 1, expired: false, size_in_bytes: 25e6, workflow_run: run }
let root: string

/** A `gh` that answers with these artifacts, and "downloads" these files. */
function fakeGh(artifacts: unknown[], files: Record<string, string>) {
  const bin = join(root, 'bin')
  const box = join(root, 'box')
  for (const folder of [bin, box]) mkdirSync(folder, { recursive: true })
  writeFileSync(join(root, 'answer.json'), JSON.stringify({ artifacts }))
  for (const [name, text] of Object.entries(files)) writeFileSync(join(box, name), text)
  writeFileSync(join(bin, 'gh'), `#!/bin/sh\necho "$@" >> '${root}/asked'\nif [ "$1" = api ]; then cat '${root}/answer.json'; else for last; do :; done; cp '${box}'/* "$last"; fi\n`)
  chmodSync(join(bin, 'gh'), 0o755)
  vi.stubEnv('PATH', `${bin}${delimiter}${process.env.PATH}`)
}
const sums = (files: Record<string, string>) => Object.entries(files).map(([name, text]) => `${createHash('sha256').update(text).digest('hex')}  ${name}\n`).join('')
const files = { [`nexus-host${exe}`]: 'engine', [`serve${exe}`]: 'server' }
const engine = () => join(root, 'resources', 'bin', `nexus-host${exe}`)

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'nexus-get-'))
  mkdirSync(join(root, 'src', 'shared', 'nexus-kit'), { recursive: true })
  writeFileSync(join(root, 'src', 'shared', 'nexus-kit', 'README.md'), `From commit ${COMMIT}.\n`)
  for (const name of ['NEXUS_HOST_BINARY', 'NEXUS_FAKE_SERVE', 'GITHUB_ACTIONS']) vi.stubEnv(name, '')
  vi.stubEnv('CARGO_TARGET_DIR', join(root, 'target'))
  for (const [key, value] of [['platform', 'linux'], ['arch', 'x64']] as const) vi.spyOn(process, key, 'get').mockReturnValue(value as never)
})
afterEach(() => {
  vi.unstubAllEnvs()
  vi.restoreAllMocks()
  rmSync(root, { recursive: true, force: true })
})

describe.skipIf(process.platform === 'win32')('npm run get', () => {
  it('puts both in place once, and asks nobody when they are there', () => {
    fakeGh([artifact], { ...files, SHA256SUMS: sums(files) })
    expect(get({ root })).toEqual({ got: ['engine', 'fake'] })
    expect(readFileSync(engine(), 'utf8')).toBe('engine')
    expect([stateOf('engine', root), stateOf('fake', root)]).toEqual(['right', 'right'])
    expect(readdirSync(join(root, '.fake')).filter((name) => name.startsWith('get-'))).toEqual([])
    rmSync(join(root, 'asked'))
    expect(get({ root })).toEqual({ got: [] })
    expect(existsSync(join(root, 'asked'))).toBe(false)
  })

  it('keeps nothing of a file that is not the one that was built', () => {
    fakeGh([artifact], { ...files, SHA256SUMS: sums({ ...files, [`serve${exe}`]: 'another' }) })
    expect(get({ root }).problem).toMatch(/did not arrive as it was built/)
    expect([stateOf('engine', root), stateOf('fake', root)]).toEqual(['none', 'none'])
  })

  it('replaces one of another commit, and leaves one that somebody built', () => {
    fakeGh([artifact], { ...files, SHA256SUMS: sums(files) })
    mkdirSync(join(root, 'resources', 'bin'), { recursive: true })
    writeFileSync(engine(), 'mine')
    expect(get({ root }).got).toEqual(['fake'])
    expect(readFileSync(engine(), 'utf8')).toBe('mine')
    writeFileSync(`${engine()}.version`, '0.15.3-beta.6')
    expect(stateOf('engine', root)).toBe('old')
    expect(get({ root }).got).toEqual(['engine'])
    expect(readFileSync(engine(), 'utf8')).toBe('engine')
  })

  it('says that GitHub has none yet', () => {
    fakeGh([], {})
    expect(get({ root }).problem).toMatch(/has not built the engine aaaaaaaa for linux-x64 yet/)
  })
})

it('takes only what main or this branch built, in this repository, and the newest', () => {
  const by = (id: number, more: object, expired = false) => ({ ...artifact, id, expired, workflow_run: { ...run, ...more } })
  const all = [by(1, {}), by(2, {}), by(3, {}, true), by(4, { head_branch: 'somebody' }), by(5, { head_repository_id: 2 })]
  expect(pick(all, 'mine')?.id).toBe(2)
  expect(pick(all, 'somebody')?.id).toBe(4)
})

it('says what is missing in plain words', () => {
  expect(why({ code: 'ENOENT' })).toMatch(/not installed/)
  expect(why({ status: 4, said: 'To get started with GitHub CLI, please run:  gh auth login' })).toMatch(/not signed in/)
  expect(why({ status: 1, said: 'gh: Not Found (HTTP 404)' })).toMatch(/does not let this account/)
  expect(why({ status: 1, said: 'error connecting to api.github.com' })).toMatch(/online/)
})
