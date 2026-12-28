import { lazy } from 'react'
import { part } from '@/models/registry'
import { prepare as preparePage } from './prepare'

/** Load the reader alongside the page so its chunk does not delay a press. */
export function prepare(...args: Parameters<typeof preparePage>) {
  void import('./components/Reader').catch(() => {})
  preparePage(...args)
}

export const PdfReader = lazy(() => import('./components/Reader').then((m) => ({ default: m.Reader })))
/** An answer that quotes a PDF. */
export const CitedAnswer = part<{ session: string; at: string; text: string }>(() => import('./components/CitedAnswer').then((m) => m.CitedAnswer))
/** Whether an answer has a quote with its page: [p.5: "words"]. */
export const quotesPages = (answer: string) => /\[pp?\.[^\]\n]{1,40}["'“‘]/i.test(answer)

export { useArrivalIndex } from './read/arrival'
