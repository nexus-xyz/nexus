import { expect, it, vi } from 'vitest'

vi.mock('electron', () => ({ app: { isPackaged: true }, shell: { openExternal: vi.fn() } }))
const { contactsHandlers, foundIn, SCRIPT } = await import('./contacts')

it('reads a refusal, a question not asked yet, and the people', () => {
  expect(foundIn('{"status":0}', 'Ana').access).toBe('ask')
  expect(foundIn('{"status":2,"contacts":[]}', 'Ana').access).toBe('denied')
  expect(foundIn('{"status":4,"contacts":[{"given":"Ana","family":"","nickname":"","phones":[["Work","555"]]}]}', 'Ana')).toEqual({ access: 'granted', people: [{ name: 'Ana', phones: [{ label: 'work', number: '555' }] }] })
})

it('a script that parses, with no name inside', () => {
  expect(() => new Function(SCRIPT)).not.toThrow()
})

it.skipIf(process.platform === 'darwin')('reads and opens nothing on another system', async () => {
  expect(await contactsHandlers['app.contacts']({ to: 'Ana', ask: true })).toEqual({ access: 'none', people: [] })
  expect(await contactsHandlers['app.message']({ number: '555', text: 'Hi' })).toBe(false)
})
