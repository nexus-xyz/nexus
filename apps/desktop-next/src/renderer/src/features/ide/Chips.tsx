import { CodeXml, ScrollText } from 'lucide-react'
import { enterIde, leaveIde, toggleIdeSession, useIdeSizes, useIsIde } from '@/models/ide'
import { hasFiles } from '@/models/workbench/files'
import { useSessionRow } from '@/models/sessions'
import { usePhone } from '@/models/settings'
import { IconButton } from '@/ui'

/** The files and the editor in the page's place, with the session beside them. */
export function IdeChip({ session }: { session: string }) {
  const on = useIsIde(session)
  // The row says when the session's server is known, and so what it offers.
  useSessionRow(session)
  // On a phone it is in the session's menu.
  const phone = usePhone()
  if (!on && (phone || !hasFiles(session))) return null
  return <IconButton icon={CodeXml} label={on ? 'Close the editor' : 'Open the editor'} active={on} aria-pressed={on} onClick={() => (on ? leaveIde(session) : enterIde(session))} />
}

export function SessionChip({ session }: { session: string }) {
  const on = useIsIde(session)
  const shown = useIdeSizes().session
  // A phone has no room for both.
  const phone = usePhone()
  if (!on || phone) return null
  return <IconButton icon={ScrollText} label={shown ? 'Hide the session' : 'Show the session'} active={shown} aria-pressed={shown} onClick={toggleIdeSession} />
}
