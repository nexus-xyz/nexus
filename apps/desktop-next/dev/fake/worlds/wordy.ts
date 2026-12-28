import type { World } from '../world'
import base from './default'

export default { ...base, rest: { wordy: true } } satisfies World
