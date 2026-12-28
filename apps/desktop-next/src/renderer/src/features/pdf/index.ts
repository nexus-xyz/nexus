import { lazy } from 'react'
import { part } from '@/models/registry'

/** A PDF to read. pdf.js and all of it load when one opens. */
export const PdfReader = lazy(() => import('./components/Reader').then((m) => ({ default: m.Reader })))
/** An answer that quotes a PDF. */
export const CitedAnswer = part<{ session: string; at: string; text: string }>(() => import('./components/CitedAnswer').then((m) => m.CitedAnswer))
/** Whether an answer has a quote with its page: [p.5: "words"]. */
export const quotesPages = (answer: string) => /\[pp?\.[^\]\n]{1,40}["'“‘]/i.test(answer)
