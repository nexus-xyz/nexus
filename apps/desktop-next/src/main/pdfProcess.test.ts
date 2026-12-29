import { EventEmitter } from 'node:events'
import { expect, it, vi } from 'vitest'
import { PDF_FRAME } from '@shared/pdfFrame'
import { smallPdfHeaps } from './pdfProcess'

vi.mock('electron', () => ({ app: {} }))

const line = () => ({ appendSwitch: vi.fn(), removeSwitch: vi.fn() })
const created = (name: string) => [{}, { frame: { name } }] as const

it('gives small heaps to the process of a PDF frame only', () => {
  const contents = new EventEmitter()
  const switches = line()
  smallPdfHeaps(contents as never, switches)
  contents.emit('frame-created', ...created('another'))
  expect(switches.appendSwitch).not.toHaveBeenCalled()

  contents.emit('frame-created', ...created(PDF_FRAME))
  expect(switches.appendSwitch).toHaveBeenCalledExactlyOnceWith('js-flags', expect.stringContaining('--optimize-for-size'))
  expect(switches.removeSwitch).not.toHaveBeenCalled()
  contents.emit('did-start-navigation', { url: 'app://pdf/pdf-reader.html' })
  expect(switches.removeSwitch).toHaveBeenCalledExactlyOnceWith('js-flags')
})
