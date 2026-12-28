import { giveFiles, moveFiles } from '@/features/composer'
import { startInCloud } from '@/features/home'
import { addToDraft, moveDraft } from '@/models/drafts'
import { flushKept } from '@/models/kept'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { endWaited, knownSession, type Waited } from '@/models/sessions'
import { dropKept, takeKept } from '@/models/sessions/ended'
import type { QueuedMessage } from '@shared/nexus-kit/protocol/types'

/**
 * From a session that takes nothing more to a new one, with all that was written here and that its agent never got:
 * `waited`, what was refused or never left this device, and what is still in the box, in that order.
 */
export function goOn(session: string, project: string | undefined, waited: readonly Waited[] = [], queue: readonly QueuedMessage[] = []) {
  const known = knownSession(session)
  const kept = takeKept(session)
  addToDraft('home', [...waited, ...kept].map(({ text }) => text.trim()).filter(Boolean).join('\n\n'))
  for (const { files } of kept) if (files?.length) giveFiles('home', files)
  moveDraft(session, 'home')
  moveFiles(session, 'home')
  // The server had these, for that session only.
  const gone = waited.flatMap(({ files }) => files ?? [])
  if (gone.length) notify('Attach these files again', { description: gone.join(', '), stays: true })
  // The words are in their new place before they leave the old one, also on the disk.
  flushKept()
  dropKept(session)
  for (const { turn } of waited) endWaited(session, turn, queue.some((one) => one.turn === turn))
  // One of the cloud with no project goes on as such.
  if (!project && known?.server === 'cloud' && known.row.kind !== 'chat') startInCloud()
  navigate('home', project ? { project } : {})
}
