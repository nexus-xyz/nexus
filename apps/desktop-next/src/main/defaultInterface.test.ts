import { expect, it, vi } from 'vitest'
import { addressFor, enterDefaultInterface, inDefaultInterface, leaveDefaultInterface } from './defaultInterface'

const page = 'app://nexus/index.html'
const windowAt = (address: string) => ({ isDestroyed: () => false, webContents: { getURL: () => address, loadURL: vi.fn(async () => {}) } })

it('holds for the whole run: each window that opens after it starts has it too', () => {
  expect(addressFor(page)).toBe(page)
  enterDefaultInterface()
  expect(inDefaultInterface()).toBe(true)
  expect(addressFor(page)).toBe(`${page}?interface=default`)
  expect(addressFor(`${page}?surface=panel`)).toBe(`${page}?surface=panel&interface=default`)
})

it('Reopen normally ends it for the whole app, and loads again each window that had it', () => {
  enterDefaultInterface()
  const plain = windowAt(`${page}?interface=default#/settings`)
  const panel = windowAt(`${page}?surface=panel&interface=default`)
  const normal = windowAt(`${page}#/`)
  leaveDefaultInterface([plain, panel, normal] as never)
  expect(inDefaultInterface()).toBe(false)
  expect(plain.webContents.loadURL).toHaveBeenCalledWith(`${page}#/settings`)
  expect(panel.webContents.loadURL).toHaveBeenCalledWith(`${page}?surface=panel`)
  expect(normal.webContents.loadURL).not.toHaveBeenCalled()
  expect(addressFor(page)).toBe(page)
})
