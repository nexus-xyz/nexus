import { expect, it, vi } from 'vitest'

vi.mock('electron', () => ({ app: { name: 'Nexus', isPackaged: true }, Menu: { buildFromTemplate: (template: unknown) => template } }))
const { buildMenu } = await import('./menu')

type Item = { label?: string; click?: () => void; submenu?: Item[] }
const all = (items: Item[]): Item[] => items.flatMap((one) => [one, ...all(one.submenu ?? [])])

it('restores the default interface in every window, out of reach of a theme', () => {
  const actions = { newWindow: vi.fn(), command: vi.fn(), everywhere: vi.fn(), updates: vi.fn(), record: vi.fn(), stopRecording: vi.fn(), recordStart: vi.fn() }
  const item = all(buildMenu(actions) as unknown as Item[]).find(({ label }) => label === 'Restore Default Interface')
  item!.click!()
  expect(actions.everywhere).toHaveBeenCalledWith('interface.restore')
  expect(actions.command).not.toHaveBeenCalled()
})
