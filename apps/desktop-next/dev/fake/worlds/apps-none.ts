import type { World } from '../world'
import apps from './apps'

export default { ...apps, rest: { ...apps.rest, apps: [] } } satisfies World
