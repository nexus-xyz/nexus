import { CLOUD, session } from '../data'
import type { World } from '../world'
import day from './default'

/** A cloud session whose history does not load the first time, and one that nothing was kept of. */
export default {
  ...day,
  cloud: { ...day.cloud, sessions: [...day.cloud.sessions, session('cs_unkept', 'Check the links', { project: 'pr_docs', where: CLOUD, minutes: 200 })] },
  unread: ['cs_docs'],
} satisfies World
