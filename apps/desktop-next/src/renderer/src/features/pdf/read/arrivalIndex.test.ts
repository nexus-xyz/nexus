import { expect, it, vi } from 'vitest'
import { saveMarks } from '../cache'
import { indexPdf } from './arrivalIndex'

vi.mock('@/services/platform', () => ({ call: vi.fn() }))
vi.mock('../cache', () => ({ cachedIndex: () => [true], cachedMarks: () => null, saveMarks: vi.fn() }))
vi.mock('../file', () => ({
  measure: vi.fn(),
  openPdf: () => ({
    close: vi.fn(),
    pdf: {
      numPages: 1,
      getPage: () => ({
        getViewport: () => ({ convertToViewportPoint: (x: number, y: number) => [x, y] }),
        getAnnotations: () => Array.from({ length: 200_000 }, (_, n) => ({
          id: String(n), subtype: 'Text', rect: [n, 0, n + 1, 1], contentsObj: { str: 'note' },
        })),
      }),
    },
  }),
}))

it('indexes a single page with more annotations than one call can take', async () => {
  await indexPdf(Uint8Array.of(1), 'a'.repeat(64), new AbortController().signal, async () => {})
  const marks = vi.mocked(saveMarks).mock.calls[0]![1]
  expect(marks).toHaveLength(200_000)
  expect(marks.at(-1)?.ref).toBe('199999')
})
