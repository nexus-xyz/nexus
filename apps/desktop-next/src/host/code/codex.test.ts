import { chmod, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeAll, expect, test, vi } from 'vitest'
import { checkCodex, suggest, troubleOf } from './codex'

let home = ''
const file = (name: string) => join(home, name)
beforeAll(async () => {
  home = await mkdtemp(join(tmpdir(), 'nexus-codex-test-'))
  // It answers as the real one does, from what it was started with. `way` says how it goes wrong.
  await writeFile(file('codex'), `#!${process.execPath}
const { readFileSync, writeFileSync, existsSync } = require('node:fs')
const way = readFileSync(${JSON.stringify(file('way'))}, 'utf8')
const args = process.argv.slice(2)
const off = args.flatMap((one, at) => args[at - 1] === '--disable' ? [[one, one === way]] : [])
const say = (m) => console.log(JSON.stringify(m))
require('node:readline').createInterface({ input: process.stdin }).on('line', (line) => {
  const { id, method, params } = JSON.parse(line)
  if (method === 'initialize') say({ id, result: {} })
  if (method === 'config/read') say({ id, result: { config: { features: Object.fromEntries(off), model_provider: 'openai', web_search: 'disabled', chatgpt_base_url: 'https://chatgpt.com/backend-api/', project_doc_max_bytes: 0, mcp_servers: {} } } })
  if (method === 'account/read') say({ id, result: { account: { type: way === 'key' ? 'apiKey' : 'chatgpt' } } })
  if (method === 'thread/start') say({ id, result: { thread: { id: 't', ephemeral: true }, modelProvider: 'openai', model: params.model, approvalPolicy: 'never', sandbox: { type: 'readOnly', networkAccess: way === 'net' }, instructionSources: [] } })
  if (method === 'turn/start') {
    writeFileSync(${JSON.stringify(file('sent'))}, JSON.stringify({ params, env: Object.keys(process.env), cwd: process.cwd() }))
    if (way === 'tool') return say({ id: 99, method: 'item/commandExecution/requestApproval', params: { threadId: 't' } })
    say({ method: 'item/completed', params: { threadId: 'other', item: { type: 'agentMessage', text: 'no' } } })
    say({ method: 'item/completed', params: { threadId: 't', item: { type: 'agentMessage', text: '{"insert":"yes"}' } } })
    say({ method: 'turn/completed', params: { threadId: 't', turn: { status: 'completed' } } })
  }
})
`)
  await chmod(file('codex'), 0o755)
  vi.stubEnv('NEXUS_CODEX_BIN', file('codex'))
  vi.stubEnv('OPENAI_API_KEY', 'sk-not-this')
  vi.stubEnv('SHELL', '')
})
afterAll(() => rm(home, { recursive: true, force: true }))

const asked = async (way: string) => {
  await rm(file('sent'), { force: true })
  await writeFile(file('way'), way)
  return suggest('{"prefix":"let a = "}').catch(troubleOf)
}

test('the answer of its own thread, from a Codex in an empty folder with no key', async () => {
  expect(await asked('')).toBe('{"insert":"yes"}')
  const { params, env, cwd } = JSON.parse(await readFile(file('sent'), 'utf8')) as { params: { input: { text: string }[] }; env: string[]; cwd: string }
  expect(params.input[0]!.text).toBe('{"prefix":"let a = "}')
  expect(env).not.toContain('OPENAI_API_KEY')
  await vi.waitFor(() => expect(existsSync(cwd)).toBe(false), 5_000)
  await expect(checkCodex()).resolves.toBeUndefined()
})

test('no code goes to one that has a tool, the network or another way to pay', async () => {
  expect(await asked('shell_tool')).toBe('configuration')
  expect(existsSync(file('sent'))).toBe(false)
  expect(await asked('net')).toBe('configuration')
  expect(existsSync(file('sent'))).toBe(false)
  expect(await asked('key')).toBe('auth')
  expect(existsSync(file('sent'))).toBe(false)
})

test('one that wants to run something is ended', async () => {
  expect(await asked('tool')).toBe('configuration')
})
