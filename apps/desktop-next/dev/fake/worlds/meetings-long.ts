import type { World } from '../world'
import base from './meetings'

// A call with more words than one answer holds.

export default { ...base, rest: { ...base.rest, meetings: { ...base.rest.meetings, meetings: base.rest.meetings.meetings.map((one) => (one.id === 'mtg_pricing' ? { ...one, turns: Array.from({ length: 620 }, (_, seq) => ({ seq, channel: 'call', speaker: `p${1 + (seq % 3)}`, startMs: seq * 9_000, text: `Sentence ${seq + 1} of a long call.` })) } : one)) } } } satisfies World
