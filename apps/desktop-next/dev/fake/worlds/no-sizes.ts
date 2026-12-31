import type { World } from '../world'
import day from './default'

// The day, on a server from before the sizes of cloud machines: it knows neither them nor how long a machine ran.

export default { ...day, rest: { noSizes: true } } satisfies World
