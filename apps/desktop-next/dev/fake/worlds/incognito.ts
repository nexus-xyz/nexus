import type { World } from '../world'
import quiet from './quiet'

/** One project, on an engine that runs incognito sessions, in an organization that allows incognito chats. */
export default { ...quiet, incognito: true } satisfies World
