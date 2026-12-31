import { useDirectorySession } from '@/models/sessions/directory'
import { Mention, MentionDot } from '@/ui'
import { directoryTone, directoryWhere } from './directory'

/** A session that this app does not list: on another computer, its dot and title, and no card, as this app has no row
 *  of it to show. Otherwise its title only. */
export function Elsewhere({ id, title }: { id: string; title: string }) {
  const elsewhere = useDirectorySession(id)
  if (!elsewhere) return title
  const where = directoryWhere(elsewhere.kind)
  return (
    <Mention lead={<MentionDot tone={directoryTone(elsewhere.status)} />} title={`${title} · ${where}`}>
      {title}
    </Mention>
  )
}
