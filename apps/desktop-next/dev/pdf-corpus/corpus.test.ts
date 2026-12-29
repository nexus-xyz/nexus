import { describe, expect, it, vi } from 'vitest'
import { chosen, defaultResults, runAll } from './run'
import { readManifest } from './ctx'

// Every feature of the PDF reader on every PDF of a folder of real documents. Skipped unless PDF_CORPUS is set:
//
//   PDF_CORPUS=<folder with manifest.json> npx vitest run dev/pdf-corpus/corpus.test.ts
//
// PDF_ONLY=<id,id>, PDF_KIND=book|article|paper, PDF_FEATURES=<feature,feature>, PDF_RESULTS=<folder>, PDF_FEATURE_SECS
// and PDF_BUDGET_SECS steer it. A failing feature is a finding, not a failing test: this test only fails if it cannot run.

// `copy.ts` opens a file in a worker of the window. Here it gets pdf.js in Node.
vi.mock('../../src/renderer/src/features/pdf/file', async () => ({ openPdf: (await import('./ctx')).openNode }))

describe.skipIf(!process.env.PDF_CORPUS)('the corpus', () => {
  it(
    'every feature on every PDF',
    async () => {
      const entries = chosen(readManifest(process.env.PDF_CORPUS!))
      expect(entries.length, 'no PDF of the manifest is chosen').toBeGreaterThan(0)
      const results = defaultResults()
      await runAll(entries, results)
      console.log(`results in ${results}`)
    },
    24 * 60 * 60 * 1000,
  )
})
