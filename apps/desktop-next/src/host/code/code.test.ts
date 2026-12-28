import { execFileSync } from 'node:child_process'
import { chmod, mkdir, mkdtemp, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import { afterAll, beforeAll, expect, test, vi } from 'vitest'
import type { CodeProblem } from '@shared/contract/code'
import { blame, readBlame } from './blame'
import { completionsOf, Documents } from './documents'
import { projectOf } from './languages'
import { type Engine, fileIn } from './place'
import { changeBetween } from './server'
import { frame, reader } from './wire'

let home = ''
let project = ''
let bin = ''
beforeAll(async () => {
  home = await realpath(await mkdtemp(join(tmpdir(), 'nexus-code-')))
  project = join(home, 'app')
  bin = join(home, 'bin')
  await mkdir(join(project, 'src'), { recursive: true })
  await mkdir(bin)
  await writeFile(join(project, 'Cargo.toml'), '')
  await writeFile(join(project, 'src', 'main.rs'), 'fn main() {}\n')
  // A language server in the few words it needs.
  await writeFile(join(bin, 'rust-analyzer'), `#!${process.execPath}
let held = ''
const send = (m) => { const b = JSON.stringify({ jsonrpc: '2.0', ...m }); process.stdout.write('Content-Length: ' + Buffer.byteLength(b) + '\\r\\n\\r\\n' + b) }
let text = '', uri = '', version = 0
const problems = () => send({ method: 'textDocument/publishDiagnostics', params: { uri, version, diagnostics: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 2 } }, severity: 2, message: 'says ' + text.trim() }] } })
const take = ({ id, method, params }) => {
  if (method === 'initialize') return send({ id, result: { capabilities: { textDocumentSync: { openClose: true, change: 2 }, hoverProvider: true, definitionProvider: true, completionProvider: {}, documentFormattingProvider: true } } })
  if (method === 'textDocument/didOpen') { ({ text, uri, version } = params.textDocument); return problems() }
  if (method === 'textDocument/didChange') {
    const { range, text: put } = params.contentChanges[0]
    const at = ({ line, character }) => text.split('\\n').slice(0, line).reduce((n, l) => n + l.length + 1, 0) + character
    text = text.slice(0, at(range.start)) + put + text.slice(at(range.end)); version = params.textDocument.version; return problems()
  }
  if (method === 'textDocument/hover') return send({ id, result: { contents: { kind: 'markdown', value: '**' + text.trim() + '**' } } })
  if (method === 'textDocument/definition') return send({ id, result: [{ uri, range: { start: { line: 4, character: 0 }, end: { line: 4, character: 1 } } }] })
  if (method === 'textDocument/formatting') return send({ id, error: { code: 1, message: 'no rustfmt\\nmore' } })
  if (method === 'shutdown') return send({ id, result: null })
  if (method === 'exit') process.exit(0)
}
process.stdin.on('data', (part) => { held += part; for (let m; (m = /^Content-Length: (\\d+)\\r\\n\\r\\n/.exec(held)) && held.length >= m[0].length + +m[1];) { const body = held.slice(m[0].length, m[0].length + +m[1]); held = held.slice(m[0].length + +m[1]); take(JSON.parse(body)) } })
`)
  await chmod(join(bin, 'rust-analyzer'), 0o755)
  vi.stubEnv('SHELL', '')
  vi.stubEnv('PATH', `${bin}${delimiter}${process.env.PATH}`)
})
afterAll(() => rm(home, { recursive: true, force: true }))

const engine = (trusted: boolean | null): Engine => ({ sessionFolder: async () => project, projectFolders: async () => ({}), trusted: async () => trusted })
const until = (check: () => unknown) => vi.waitFor(() => expect(check()).toBeTruthy(), 4_000)

test('blame: a commit names itself once, and its lines come in any order', () => {
  const [a, b] = ['a'.repeat(40), 'b'.repeat(40)]
  const found = readBlame(`${a} 3 3 1\nauthor Jane Doe\nauthor-time 1700000000\nsummary Change the parser\nfilename a.rs\n${b} 1 2 1\nauthor Sam\nauthor-time 5\nsummary Begin\nfilename a.rs\n${a} 1 1 1\nfilename a.rs\n`)
  expect(found.lines).toEqual([0, 1, 0])
  expect(found.commits[0]).toEqual({ author: 'Jane Doe', time: 1700000000, summary: 'Change the parser' })
})

test('blame of a real repository, and none where there is no commit of the file', async () => {
  const git = (...args: string[]) => execFileSync('git', ['-C', project, '-c', 'user.name=Sam', '-c', 'user.email=sam@example.com', ...args], { stdio: 'ignore' })
  git('init', '-b', 'main')
  git('add', 'src/main.rs')
  git('commit', '-m', 'Start')
  expect(await blame(join(project, 'src', 'main.rs'))).toMatchObject({ lines: [0], commits: [{ author: 'Sam', summary: 'Start' }] })
  expect(await blame(join(project, 'Cargo.toml'))).toBeNull()
})

test('a file outside of the folder is refused, also behind a link', async () => {
  await writeFile(join(home, 'secret'), 'x')
  await symlink(join(home, 'secret'), join(project, 'link'))
  await expect(fileIn(project, '../secret')).rejects.toThrow('outside')
  await expect(fileIn(project, 'link')).rejects.toThrow('outside')
  expect(await fileIn(project, 'src/main.rs')).toBe(join(project, 'src', 'main.rs'))
})

test('the project of a file is the nearest one in the folder', async () => {
  expect(await projectOf('rust', project, join(project, 'src', 'main.rs'))).toBe(project)
  expect(await projectOf('csharp', project, join(project, 'a.cs'))).toBeUndefined()
  expect(await projectOf('go', project, join(project, 'a.go'))).toBe(project)
})

test('messages come whole, however they are cut', () => {
  const got: unknown[] = []
  const take = reader((message) => got.push(message))
  const bytes = Buffer.concat([frame({ id: 1, result: 'é' }), frame({ id: 2 })])
  for (const byte of bytes) take(Buffer.from([byte]))
  take(bytes)
  expect(got).toEqual([{ id: 1, result: 'é' }, { id: 2 }, { id: 1, result: 'é' }, { id: 2 }])
  expect(() => reader(() => {})(Buffer.from('Content-Length: 99999999\r\n\r\n'))).toThrow()
})

test('a change is the part that differs, and no character is cut in two', () => {
  expect(changeBetween('a\nbc\nd', 'a\nbXc\nd')).toEqual({ range: { start: { line: 1, character: 1 }, end: { line: 1, character: 1 } }, text: 'X' })
  expect(changeBetween('😀', '😁')).toEqual({ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 2 } }, text: '😁' })
  expect(changeBetween('a\r\nb', 'a\nb').text).toBe('\n')
})

test('a completion that also changes another place is left out', () => {
  const range = { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }
  const found = completionsOf({ items: [{ label: 'a', kind: 3, textEdit: { range, newText: 'a()' } }, { label: 'b', additionalTextEdits: [{ range, newText: 'import b' }] }, { label: 'c', insertTextFormat: 2, insertText: 'c(${1})' }] })
  expect(found.map(({ insert, snippet, kind }) => [insert, snippet, kind])).toEqual([['a()', false, 'function'], ['c(${1})', true, undefined]])
})

test('a server runs only in a trusted folder, and follows the text', async () => {
  const problems: [number, CodeProblem[]][] = []
  const events = { problems: (_doc: string, version: number, found: CodeProblem[]) => void problems.push([version, found]), gone: () => {} }
  const file = { place: 'cs_trust', path: 'src/main.rs', text: 'one\n' }
  expect(await new Documents(engine(null), events).open({ doc: 'd0', ...file })).toEqual({ off: 'trust', server: 'rust-analyzer' })

  const documents = new Documents(engine(true), events)
  expect(await documents.open({ doc: 'd1', ...file })).toEqual({ server: 'rust-analyzer', formats: true })
  await until(() => problems.some(([version, [one]]) => version === 1 && one?.message === 'says one' && one.severity === 'warning'))
  documents.change({ doc: 'd1', version: 2, text: 'one two\n' })
  await until(() => problems.some(([version, [one]]) => version === 2 && one?.message === 'says one two'))
  const at = { line: 0, character: 1 }
  expect(await documents.hover({ doc: 'd1', version: 2, at })).toEqual({ text: '**one two**' })
  // About a text that is not the one here any more there is no answer.
  expect(await documents.hover({ doc: 'd1', version: 1, at })).toBeNull()
  expect(await documents.definition({ doc: 'd1', version: 2, at })).toEqual({ path: 'src/main.rs', line: 5 })
  await expect(documents.format({ doc: 'd1', version: 2, tab: 2 })).rejects.toThrow(/^no rustfmt$/)
  expect(documents.keep({ docs: ['d1', 'gone'] })).toEqual(['gone'])
  documents.close({ doc: 'd1' })
  expect(documents.keep({ docs: ['d1'] })).toEqual(['d1'])
})
