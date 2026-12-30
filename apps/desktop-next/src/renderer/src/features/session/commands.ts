import { startInCloud, useChosen } from '@/features/home'
import { ownCommand } from '@/features/composer'
import { openModes, openPicker } from '@/features/model-picker'
import { showConnection } from '@/features/side-pane'
import { openSideChat } from '@/models/beside'
import { addToDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { commands } from '@/models/registry'
import { knownSession, restartAgent, updateSession } from '@/models/sessions'
import { worksInFolder } from '@/models/sessions/lists'
import { compact } from '@/lib/format'
import { panelOf, togglePanel } from '@/models/workbench/panel'
import { openTool } from '@/models/pane'
import { useRenaming } from './renaming'

/** Opens what a command toggles, where the session has it. */
function show(session: string, id: 'terminal.toggle' | 'browser.toggle') {
  if (commands.get(id)?.when?.() === false) return notify(`This session has no ${id === 'terminal.toggle' ? 'terminal' : 'browser'}.`)
  if (id === 'browser.toggle') return openTool(session, 'browser')
  if (panelOf(session).show === 'hidden') togglePanel(session)
}

/** "Context: 38% used (76K of 200K tokens)." */
export function contextWords(details: { contextTokens?: number | null; contextWindow?: number | null } | null | undefined): string {
  const { contextTokens: used, contextWindow: of } = details ?? {}
  return used && of ? `Context: ${Math.round((used / of) * 100)}% used (${compact(used)} of ${compact(of)} tokens).` : "This agent doesn't say how much context is used."
}

/** Does what a command of Nexus's own says. False: it is a message for the agent. `/compact` goes to the agent too (SessionComposer). */
export function runOwn(session: string, text: string, beside: boolean): boolean {
  const asked = ownCommand(text)
  const row = knownSession(session)?.row
  if (!asked || !row || !worksInFolder(row)) return false
  const { name, words } = asked
  if (name === 'context') return notify(contextWords(row.details)), true
  if (name === 'status') return showConnection(session), true
  // A side chat has no model picker, terminal or name of its own.
  if (beside) return false
  // Refused, the question is back in the box, as it was typed.
  if (name === 'side') void openSideChat(session, words || undefined).then((opened) => opened || addToDraft(session, text))
  else if (name === 'clear') {
    const { agent, model, effort, mode } = row
    useChosen.setState({ ...(agent && { agent }), ...(model && { model }), ...(effort && { effort }), ...(mode && { mode }), of: row.project ?? undefined }, true)
    if (!row.project && row.where.kind === 'cloud') startInCloud()
    navigate('home', { project: row.project ?? undefined })
  } else if (name === 'model' || name === 'effort') openPicker(true)
  else if (name === 'permissions') openModes()
  else if (name === 'rename') words ? void updateSession(session, { title: words }) : useRenaming.setState(session, true)
  else if (name === 'terminal') show(session, 'terminal.toggle')
  else if (name === 'browser') show(session, 'browser.toggle')
  else if (name === 'restart') void restartAgent(session)
  else if (name === 'mcp') navigate('settings', { section: 'mcp' })
  else if (name === 'help') openOverlay('shortcuts')
  else return false
  return true
}
