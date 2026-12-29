import { Keyboard } from 'lucide-react'
import { copyBranch } from '@/features/sidebar'
import { messageBox } from '@/models/box'
import { navigate, useNavigation } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { commands, defineCommand, defineOverlay, part } from '@/models/registry'
import { deletes } from '@/models/fullDelete'
import { knownSession, sessionOf, updateSession, listsOf, useSidebar } from '@/models/sessions'
import { now } from '@/services/core'
import { platform } from '@/services/platform'

// The keys that move between sessions and act on the open one. Other features name the keys of their own commands.

declare module '@/models/registry' {
  interface Overlays {
    shortcuts: object
    'delete-session': { session: string }
  }
}
defineOverlay({ id: 'shortcuts', component: part(() => import('./CheatSheet').then((m) => m.CheatSheet)) })

const open = () => sessionOf(useNavigation.getState().route)
/** The sessions of the sidebar, from the top. */
const listed = () => listsOf(useSidebar.getState().rail.work).flatMap((group) => group.rows.map((row) => row.id))
const go = (session: string | undefined) => session && navigate('session', { session })
const step = (by: 1 | -1) => {
  const all = listed()
  const at = all.indexOf(open() ?? '')
  go(all[at < 0 ? (by > 0 ? 0 : all.length - 1) : (at + by + all.length) % all.length])
}

const sessions = 'Sessions'
for (let n = 1; n <= 9; n++)
  defineCommand({ id: `session.jump${n}`, label: n === 1 ? 'Jump to a session by its number' : `Jump to session ${n}`, keys: `Mod+${n}`, group: sessions, palette: false, when: () => listed().length >= n, run: () => go(listed()[n - 1]) })
defineCommand({ id: 'session.previous', label: 'Previous session', keys: 'Mod+Shift+[', group: sessions, run: () => step(-1) })
defineCommand({ id: 'session.next', label: 'Next session', keys: 'Mod+Shift+]', group: sessions, run: () => step(1) })

const group = 'Session'
const snoozedUntil = (session: string) => Date.parse(knownSession(session)?.row.listing?.snoozedUntil ?? '')
defineCommand({
  id: 'session.snooze',
  label: 'Snooze or unsnooze',
  keys: 'Mod+Shift+H',
  group,
  when: () => !!knownSession(open() ?? '')?.row.listing,
  run: () => {
    const session = open()!
    if (snoozedUntil(session) > now()) void updateSession(session, { snoozedUntil: '1970-01-01T00:00:00Z' })
    else openOverlay('snooze', { sessions: [session] })
  },
})
defineCommand({ id: 'session.copy-branch', label: 'Copy branch name', keys: 'Mod+Shift+C', group, when: () => !!knownSession(open() ?? '') && knownSession(open()!)!.row.kind !== 'chat', run: () => copyBranch(open()!) })
defineCommand({
  id: 'session.delete',
  label: 'Delete the session',
  keys: 'Mod+Backspace',
  group,
  when: () => deletes(open()),
  // In a box with text in it the keys delete text.
  keyWhen: ({ target }) => !(target instanceof HTMLTextAreaElement || target instanceof HTMLInputElement ? target.value : target instanceof HTMLElement && target.isContentEditable && target.textContent),
  run: () => openOverlay('delete-session', { session: open()! }),
})
defineCommand({
  id: 'composer.focus',
  label: 'Write a message',
  keys: 'Mod+L',
  group,
  when: () => !!messageBox(),
  run: () => messageBox()?.focus(),
})

defineCommand({ id: 'shortcuts.sheet', label: 'Show all keyboard shortcuts', icon: Keyboard, keys: 'Alt+/', group: 'Help', run: () => openOverlay('shortcuts') })

// Second keys for commands that have their own. They do not show in any list.
const elsewhere = () => platform().os !== 'mac'
const alias = (id: string, keys: string, of: string, keyWhen?: () => boolean) => defineCommand({ keyWhen, id: `${id}.alias`, label: id, keys, palette: false, when: () => commands.get(of)?.when?.() !== false && !!commands.get(of), run: () => commands.get(of)!.run() })
alias('session.stop', 'Mod+.', 'session.stop')
alias('session.find-previous', 'Mod+Shift+G', 'session.find-previous')
// Alt with an arrow moves by a word in a Mac's text fields, so it goes back and forward only elsewhere.
alias('nav.back', 'Alt+ArrowLeft', 'nav.back', elsewhere)
alias('nav.forward', 'Alt+ArrowRight', 'nav.forward', elsewhere)
