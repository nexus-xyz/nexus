import { beforeEach, expect, it, vi } from 'vitest'
import { PageAnswers, type CallingPage } from './answers'

const wire = vi.hoisted(() => ({ call: vi.fn(), listen: vi.fn() }))
vi.mock('@/services/platform', () => ({ call: wire.call }))
vi.mock('../edit/server', () => ({ listen: wire.listen }))
beforeEach(() => void (wire.call.mockReset(), wire.listen.mockReset()))

const refused = (status: number, code: string | null = null) => Object.assign(new Error('Words of Nexus with a secret'), { status, code })
/** A page in a frame: `ask` is one call of its code. */
function pageOf(extra: Partial<CallingPage> = {}) {
  const waits = new Map<unknown, (answer: unknown) => void>()
  const events: unknown[] = []
  const may = vi.fn(() => Promise.resolve(true))
  const answers = new PageAnswers({ id: 'pag_a', may, say: (said) => ('id' in said ? waits.get(said.id)?.(said) : void events.push(said)), ...extra })
  let last = 0
  const ask = (method: string, params?: unknown) => new Promise<{ result?: unknown; error?: { code: string; message: string } }>((done) => (waits.set(++last, done as never), answers.hear({ nexus: 1, id: last, method, params })))
  return { answers, ask, may, events }
}
const codeOf = async (answer: Promise<{ error?: { code: string } }>) => (await answer).error?.code

it('hears only calls, and answers each by its id', async () => {
  const say = vi.fn()
  const { answers } = pageOf({ say })
  for (const said of [null, 'complete', { id: 1, method: 'complete' }, { nexus: 2, id: 1, method: 'x' }, { nexus: 1, method: 'x' }, { nexus: 1, id: {}, method: 'x' }, { nexus: 1, id: 'x'.repeat(65), method: 'x' }, { nexusDesign: 1, type: 'ready' }]) expect(answers.hear(said)).toBe(false)
  expect(answers.hear({ nexus: 1, id: 'one', method: 'constructor' })).toBe(true)
  await vi.waitFor(() => expect(say).toHaveBeenCalledWith({ nexus: 1, id: 'one', error: { code: 'unknown_method', message: expect.any(String) as string } }))
})

it('asks a model with a prompt or with messages, and with nothing else', async () => {
  const { ask } = pageOf()
  wire.call.mockResolvedValue('Fine.')
  expect(await ask('complete', 'How are we?')).toMatchObject({ result: 'Fine.' })
  expect(wire.call).toHaveBeenLastCalledWith('pageCalls.complete', { messages: [{ role: 'user', content: 'How are we?' }], maxTokens: 1024 })
  await ask('complete', { messages: [{ role: 'system', content: 'Short.' }, { role: 'user', content: 'Hi' }], maxTokens: 4096 })
  expect(wire.call).toHaveBeenLastCalledWith('pageCalls.complete', { messages: [{ role: 'system', content: 'Short.' }, { role: 'user', content: 'Hi' }], maxTokens: 4096 })
  const one = { role: 'user', content: 'a' }
  for (const bad of ['', 7, { messages: [] }, { messages: [one], model: 'dear' }, { messages: [{ ...one, role: 'tool' }] }, { messages: [{ ...one, name: 'x' }] }, { messages: [one], maxTokens: 4097 }, { messages: [one], maxTokens: 1.5 }, { messages: Array.from({ length: 51 }, () => one) }, 'a'.repeat(50_001)]) expect(await codeOf(ask('complete', bad))).toBe('bad_request')
  expect(wire.call).toHaveBeenCalledTimes(2)
})

it('pays for nothing without a yes, in a page that is not saved, or after the page is gone', async () => {
  expect(await codeOf(pageOf({ may: () => Promise.resolve(false) }).ask('complete', 'Hi'))).toBe('denied')
  expect(await codeOf(pageOf({ preview: true }).ask('complete', 'Hi'))).toBe('preview')
  let yes!: (may: boolean) => void
  const { answers, ask } = pageOf({ may: () => new Promise((done) => (yes = done)) })
  void ask('complete', 'Hi')
  answers.end()
  yes(true)
  await new Promise((go) => setTimeout(go))
  expect(wire.call).not.toHaveBeenCalled()
})

it('takes two questions to a model at once, and more after one is done', async () => {
  const { ask } = pageOf()
  const done: ((words: string) => void)[] = []
  wire.call.mockImplementation(() => new Promise((go) => done.push(go)))
  const first = ask('complete', '1')
  const second = ask('complete', '2')
  expect(await codeOf(ask('complete', '3'))).toBe('busy')
  done[0]!('one')
  await first
  const fourth = ask('complete', '4')
  await vi.waitFor(() => expect(done).toHaveLength(3))
  done.forEach((go) => go('x'))
  expect((await second).result).toBe('x')
  expect((await fourth).result).toBe('x')
})

it('keeps values for the reader, and for all after a yes', async () => {
  const { ask, may } = pageOf()
  wire.call.mockResolvedValue(undefined)
  expect(await ask('storage.set', { key: 'a', value: '1' })).toMatchObject({ result: { key: 'a', value: '1', shared: false } })
  expect(may).not.toHaveBeenCalled()
  await ask('storage.set', { key: 'a', value: '2', options: true })
  expect(may).toHaveBeenCalledWith('shared')
  expect(wire.call).toHaveBeenLastCalledWith('pageCalls.set', { id: 'pag_a', scope: 'shared', key: 'a', value: '2' })
  wire.call.mockResolvedValue(null)
  expect(await ask('storage.get', { key: 'a', options: { shared: true } })).toEqual({ nexus: 1, id: 3, result: null })
  expect(may).toHaveBeenCalledTimes(1)
  for (const bad of [{ key: '' }, { key: '..' }, { key: 'a', page: 'pag_b' }, { key: 'a', options: { shared: 1 } }, { key: 'x'.repeat(201) }]) expect(await codeOf(ask('storage.get', bad))).toBe('bad_request')
  expect(await codeOf(ask('storage.set', { key: 'a', value: 1 }))).toBe('bad_request')
  const no = pageOf({ may: () => Promise.resolve(false) })
  expect(await codeOf(no.ask('storage.delete', { key: 'a', options: true }))).toBe('cancelled')
  const typed = pageOf({ preview: true })
  expect(await codeOf(typed.ask('storage.set', { key: 'a', value: '1' }))).toBe('preview')
  expect((await typed.ask('storage.get', { key: 'a' })).result).toBeNull()
})

it('lists every key, part after part', async () => {
  const { ask } = pageOf()
  wire.call.mockResolvedValueOnce({ keys: ['a1', 'a2'], next: '2' }).mockResolvedValueOnce({ keys: ['a3'] })
  expect((await ask('storage.list', { prefix: 'a' })).result).toEqual({ keys: ['a1', 'a2', 'a3'], prefix: 'a', shared: false })
  expect(wire.call).toHaveBeenLastCalledWith('pageCalls.list', { id: 'pag_a', scope: 'personal', prefix: 'a', cursor: '2' })
})

it('reads a file of the version on the screen, as text or as bytes', async () => {
  const { ask } = pageOf({ version: 3 })
  wire.call.mockResolvedValue({ type: 'text/csv', data: btoa('a,b') })
  expect((await ask('fs.readFile', { name: 'a.csv' })).result).toBe('a,b')
  expect(wire.call).toHaveBeenLastCalledWith('pageCalls.file', { id: 'pag_a', name: 'a.csv', version: 3 })
  wire.call.mockResolvedValue({ type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', data: btoa('PK') })
  expect((await ask('fs.readFile', { name: 'a.xlsx' })).result).toEqual(new Uint8Array([80, 75]))
  expect((await ask('fs.readFile', { name: 'a.xlsx', options: { encoding: 'UTF-8' } })).result).toBe('PK')
  for (const bad of [{ name: '../a' }, { name: '..' }, { name: 'a', options: 'latin1' }]) expect(await codeOf(ask('fs.readFile', bad))).toBe('bad_request')
})

it('has no rows of a query that waits for its owner, and tells of new ones once', async () => {
  const { ask, events } = pageOf()
  wire.call.mockRejectedValueOnce(refused(409, 'page_query_pending'))
  expect((await ask('query', { name: 'signups' })).result).toEqual({ columns: [], rows: [], truncated: false, readAt: null, pending: true })
  expect(await codeOf(ask('query', { name: 'Drop table' }))).toBe('bad_request')
  await ask('query.subscribe')
  await ask('query.subscribe')
  expect(wire.listen).toHaveBeenCalledTimes(1)
  const [id, on] = wire.listen.mock.calls[0] as [string, { events(all: object[]): void }]
  expect(id).toBe('pag_a')
  on.events([{ type: 'version', version: 2, sha: '' }, { type: 'query', name: 'signups', paramsKey: 'k', readAt: 'now' }])
  expect(events).toEqual([{ nexus: 1, event: 'query', data: { name: 'signups', paramsKey: 'k', readAt: 'now' } }])
})

it("says why in a code, and never in Nexus's own words", async () => {
  const { ask } = pageOf()
  const after = async (error: unknown, method: string, params: unknown) => {
    wire.call.mockRejectedValueOnce(error)
    const { error: said } = await ask(method, params)
    expect(said!.message).not.toContain('secret')
    return said!.code
  }
  expect(await Promise.all([after(refused(401), 'complete', 'Hi')])).toEqual(['signed_out'])
  expect(await after(refused(402), 'complete', 'Hi')).toBe('limit')
  expect(await after(refused(403), 'complete', 'Hi')).toBe('refused')
  expect(await after(refused(0), 'complete', 'Hi')).toBe('failed')
  expect(await after(refused(413, 'page_storage_full'), 'storage.set', { key: 'a', value: 'b' })).toBe('page_storage_full')
  expect(await after(refused(404, 'not_found'), 'storage.get', { key: 'a' })).toBe('unavailable')
  expect(await after(refused(404, 'page_file_not_found'), 'fs.readFile', { name: 'a' })).toBe('file_not_found')
  expect(await after(refused(403, 'forbidden'), 'query', { name: 'a' })).toBe('page_query_unavailable')
  expect(await after(refused(404, 'page_queries_off'), 'query', { name: 'a' })).toBe('page_queries_off')
})
