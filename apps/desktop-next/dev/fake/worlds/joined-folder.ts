import day from './default'
import type { World } from '../world'

// The Gateway project docs, on this computer as the folder `api`, which holds two repositories and no agent settings of
// its own: no session card asks to trust it, yet its sessions start nothing until it is trusted.
export default { ...day, repositories: { pr_api: ['github.com/acme/docs', 'github.com/acme/handbook'] } } satisfies World
