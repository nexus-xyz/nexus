import { knownSession, type Known } from '@/models/sessions'

const shares = (known: Known | undefined) => known?.server === 'cloud' && known.row.kind === 'chat' && known.row.agent !== 'nexus'
/** A session that Nexus keeps by itself: in the cloud, with no project. The website shares the same ones. A session with
 *  an agent's folder, here or in the cloud, has no share, and neither has a conversation with Nexus's own agent. */
export const canShare = (session: string) => shares(knownSession(session))
