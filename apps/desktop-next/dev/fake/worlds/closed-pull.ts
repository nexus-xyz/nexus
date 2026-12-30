import type { World } from '../world'
import cloud from './cloud-pull'

const { cs_ready } = cloud.remotes
export default {
  ...cloud,
  remotes: { ...cloud.remotes, cs_ready: { ...cs_ready, pulls: cs_ready.pulls.map((pull) => ({ ...pull, state: 'closed' })) } },
} satisfies World
