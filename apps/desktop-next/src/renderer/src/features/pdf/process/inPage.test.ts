import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type * as Platform from '@/services/platform'
import type { ReaderProps } from '../components/Reader'
import { PdfPane, prepareReader } from './PdfPane'
import { warmReader } from './host'

vi.mock('@/services/platform', async importOriginal => ({
  ...await importOriginal<typeof Platform>(),
  platform: () => ({ kind: 'desktop' }),
}))
vi.mock('./host', () => ({ Pane: class {}, warmReader: vi.fn() }))

const props = { file: 'a.pdf', source: { sha256: 'a' } } as ReaderProps
const lazy = Symbol.for('react.lazy')
const drawnBy = () => (PdfPane(props).type as { $$typeof?: symbol }).$$typeof === lazy ? 'page' : 'frame'

beforeEach(() => {
  vi.stubGlobal('location', { origin: 'app://nexus' })
  vi.mocked(warmReader).mockClear()
})
afterEach(() => { vi.unstubAllEnvs(); vi.unstubAllGlobals() })

it('reads in the page on the dev server, whose page may not frame the reader', () => {
  vi.stubEnv('DEV', true)
  expect(drawnBy()).toBe('page')
  prepareReader()
  expect(warmReader).not.toHaveBeenCalled()
})

it('reads only in the frame in a built desktop app', () => {
  vi.stubEnv('DEV', false)
  expect(drawnBy()).toBe('frame')
  prepareReader()
  expect(warmReader).toHaveBeenCalledOnce()
})
