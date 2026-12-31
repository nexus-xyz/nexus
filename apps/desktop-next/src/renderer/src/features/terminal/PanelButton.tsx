import { SquareTerminal } from 'lucide-react'
import { keyCaps } from '@/models/keys'
import { togglePanel, usePanel } from '@/models/workbench/panel'
import { hasTerminals } from '@/models/workbench/terminals'
import { usePhone } from '@/models/settings'
import { usePersonOnly, useSessionRow } from '@/models/sessions'
import { IconButton } from '@/ui'

/** Shows and hides the terminals under the page. */
export function PanelButton({ session }: { session: string }) {
  const shown = usePanel(session).show !== 'hidden'
  // The row says when the session's server is known, and so what it offers.
  useSessionRow(session)
  usePersonOnly(session)
  // On a phone it is in the session's menu.
  const phone = usePhone()
  if (!hasTerminals(session) || (phone && !shown)) return null
  return <IconButton icon={SquareTerminal} label={shown ? 'Hide the terminal' : 'Show the terminal'} shortcut={keyCaps('Ctrl+`')} active={shown} aria-pressed={shown} onClick={() => togglePanel(session)} />
}
