import type { Row } from '@/models/sessions'
import { askedOf, isOwnCall, serviceOf, toolDetail, toolTarget, toolWords } from '@/lib/toolWords'

/** What a call that runs says, as text that compares: its service, its words and what it is about, a line each. */
export const liveCall = (words: string, about = '', service = '') => [service, words, about].join('\n')
export const callNow = ({ name, input }: Extract<Row, { kind: 'tool' }>, whole = false) => liveCall(toolWords(name, input).now, (whole ? toolDetail : toolTarget)(askedOf(name, input)), isOwnCall(name, input) ? '' : serviceOf(name, input))
