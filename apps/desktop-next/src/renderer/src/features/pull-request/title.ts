import type { SessionGit } from '@shared/nexus-kit/protocol/types'

/** What the branch adds, in its newest commit's words. With no commit of its own, the newest is somebody else's. */
export const titleFor = (git: SessionGit, session: string | undefined) => (git.base?.ahead === 0 ? session : git.commits?.[0]?.subject) ?? ''
