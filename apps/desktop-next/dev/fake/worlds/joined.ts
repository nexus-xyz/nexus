import day from './default'
import type { World } from '../world'

export default { ...day, repositories: { pr_app: ['github.com/acme/docs'] } } satisfies World
