import { lazy } from 'react'
import { part, whole } from '@/models/registry'
import type { prepare as preparePage } from './prepare'

/** Load the reader alongside the page so its chunk does not delay a press. Both load apart from the session's page. */
export function prepare(...args: Parameters<typeof preparePage>) {
  void import('./process/PdfPane').then(m => m.prepareReader()).catch(() => {})
  void import('./prepare').then((m) => m.prepare(...args)).catch(() => {})
}

/** Not a `lazy`: that one shows its stand-in for 300 ms, also when the code is there. */
export const PdfReader = whole(part(() => import('./process/PdfPane').then((m) => m.PdfPane)))
/** An answer that quotes a PDF. */
export const CitedAnswer = part<{ session: string; at: string; text: string }>(() => import('./components/CitedAnswer').then((m) => m.CitedAnswer))
/** Whether an answer has a quote with its page: [p.5: "words"]. */
export const quotesPages = (answer: string) => /\[pp?\.[^\]\n]{1,40}["'“‘]/i.test(answer)

/** Indexes the PDFs that arrive in a session's folder and draws nothing; put it in a `<Suspense>`. If its code does not come, nothing is indexed early. */
export const ArrivalIndex = lazy(() =>
  import('./read/arrival')
    .then((m) => ({ default: m.ArrivalIndex }))
    .catch(() => ({ default: () => null })),
)
