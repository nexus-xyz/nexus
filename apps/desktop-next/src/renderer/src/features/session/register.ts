import { openSideChat } from '@/models/beside'
import { openOverlay } from '@/models/overlay'
import { Archive, ArchiveRestore, Check, Clock3, Copy, Download, MessageSquarePlus, Pencil, Pin, PinOff, Search, Square, Undo2, Users } from 'lucide-react'
import { defineRoute, navigate, useNavigation } from '@/models/navigation'
import { ahead, defineCommand, defineMenuItem, defineOverlay, defineSlot, defineToolBody, part, defineTool, sessionParts } from '@/models/registry'
import { archive } from '@/models/archive'
import { canRestore, hasMachine, keepLive, knownSession, liveNow, type Picture, sessionOf, stopTurn, updateSession, viewOf } from '@/models/sessions'
import { COPY } from '@/features/menus'
import { failed } from '@/models/notices'
import { now } from '@/services/core'
import { openFind, findStep, jump } from './find'
import { asksToAct } from './prompts'
import { cardFor, mayAllow, meantFor } from './approval'
import { useRenaming } from './renaming'

declare module '@/models/navigation/route' {
  interface Routes {
    /** `message`: the server's id of the message to go to. */
    session: { session: string; message?: string }
  }
}
defineRoute({ id: 'session', path: '/session/:session', title: 'Session', component: part(() => Promise.all([import('./SessionView'), sessionParts()]).then(([m]) => m.SessionView), 'first'), view: ({ session }) => viewOf(session), keep: ({ session }) => keepLive(session) })

ahead(() => import('./warm').then((m) => m.warm()))
// The line of a start is there with its page.
ahead(() => import('./components/StartLine'))

declare module '@/models/registry' {
  interface Overlays {
    /** `via`, `model` and `account`: what the person picked with the agent. */
    handoff: { session: string; to: string; via?: string; model?: string; account?: string }
    rewind: { session: string; seq: number; text: string; images: readonly Picture[] }
  }
}
defineSlot({ slot: 'session.tray', id: 'session.handed-off', order: 3, component: part(() => import('./components/HandedOff').then((m) => m.HandedOff), 'first') })
defineSlot({ slot: 'session.header', id: 'session.crew-pill', order: 1, fixed: true, component: part(() => import('./components/CrewPill').then((m) => m.CrewInBar), 'first') })
defineSlot({ slot: 'session.tray', id: 'session.held-request', order: 1, component: part(() => import('./components/StartRequest').then((m) => m.HeldRequest), 'first') })
defineSlot({ slot: 'session.tray', id: 'session.crew-line', order: 2, component: part(() => import('./components/CrewLine').then((m) => m.CrewLine), 'first') })
defineSlot({ slot: 'home.setup', id: 'home.folder-trust', order: 1, component: part(() => import('./components/FolderTrust').then((m) => m.FolderQuestion)) })
defineSlot({ slot: 'session.header', id: 'session.folder-trust', order: 2, fixed: true, component: part(() => import('./components/FolderTrust').then((m) => m.TrustShield), 'first') })
defineSlot({ slot: 'session.tray', id: 'session.folder-trust-line', order: 0, component: part(() => import('./components/FolderTrust').then((m) => m.TrustLine), 'first') })
defineTool({ id: 'agents', label: 'Agents', icon: Users, order: 50, component: part(() => import('./components/Agents').then((m) => m.Agents)) })
defineCommand({ id: 'session.side-chat', label: 'New side chat', icon: MessageSquarePlus, keys: 'Panel+7', group: 'Session', when: () => !!live() && hasMachine(open()!), run: () => void openSideChat(open()!) })
defineOverlay({ id: 'rewind', component: part(() => import('./components/Rewind').then((m) => m.Rewind)) })
defineOverlay({ id: 'handoff', component: part(() => import('./components/Handoff').then((m) => m.Handoff)) })

defineToolBody({ id: 'edit', tools: ['Edit', 'MultiEdit', 'Write'], component: part(() => import('./components/EditBody').then((m) => m.EditBody), 'first') })
defineToolBody({ id: 'plan', tools: ['ExitPlanMode', 'TodoWrite'], component: part(() => import('./components/PlanBody').then((m) => m.PlanBody)) })

// ---- Commands on the open session

const open = () => sessionOf(useNavigation.getState().route)
const live = () => {
  const session = open()
  return session ? liveNow(session) : undefined
}
const group = 'Session'

defineCommand({ id: 'session.stop', label: 'Stop the agent', icon: Square, keys: 'Escape', group, fixed: true, when: () => live()?.turn !== undefined, keyWhen: () => !asksToAct(live()?.prompts ?? []), run: () => stopTurn(open()!) })
defineCommand({
  id: 'session.allow',
  label: "Allow the agent's request",
  icon: Check,
  keys: 'Mod+Enter',
  group,
  fixed: true,
  when: () => cardFor(open())?.whole === true,
  keyWhen(event) {
    const card = cardFor(open())!
    return meantFor(card, event.target) && mayAllow(card, performance.now(), event.repeat)
  },
  run: () => cardFor(open())?.allow(),
})
defineCommand({ id: 'session.rename', label: 'Rename the session', icon: Pencil, keys: 'F2', group, when: () => !!open(), run: () => useRenaming.setState(open()!, true) })
defineCommand({ id: 'session.archive', label: 'Archive the session', icon: Archive, keys: 'Mod+Shift+S', group, when: () => !!open(), run: () => archive(open()!) })

defineCommand({ id: 'session.find', label: 'Find in this session', icon: Search, keys: 'Mod+F', group, when: () => !!open(), run: openFind })
defineCommand({ id: 'session.find-next', label: 'Find the next match', keys: 'F3', group, when: () => !!open(), run: () => findStep(1) })
defineCommand({ id: 'session.find-previous', label: 'Find the previous match', keys: 'Shift+F3', group, palette: false, when: () => !!open(), run: () => findStep(-1) })
defineCommand({ id: 'session.find-again', label: 'Find again', keys: 'Mod+G', group, palette: false, when: () => !!open(), run: () => findStep(1) })

// In a box with text in it, these keys move the cursor.
const reading = ({ target }: KeyboardEvent) => !(target instanceof HTMLTextAreaElement || target instanceof HTMLInputElement ? target.value : false)
const jumps = [
  ['previous', 'Mod+Alt+ArrowUp', 'Go to your previous message'],
  ['next', 'Mod+Alt+ArrowDown', 'Go to your next message'],
  ['top', 'Mod+Home', 'Go to the top of the session'],
  ['end', 'Mod+End', 'Go to the latest'],
] as const
for (const [to, keys, label] of jumps) defineCommand({ id: `session.jump.${to}`, label, keys, group, when: () => !!open(), keyWhen: reading, run: () => jump(open()!, to) })

// Only a press loads what it does.
const readSave = () => import('./save')
const copy = (session: string) => void readSave().then((m) => m.copy(session), failed("Couldn't copy the session"))
const download = (session: string) => void readSave().then((m) => m.download(session), failed("Couldn't save the session"))
defineCommand({ id: 'session.copy-markdown', label: 'Copy the conversation as Markdown', icon: Copy, group, when: () => !!live(), run: () => copy(open()!) })
defineCommand({ id: 'session.export', label: 'Download the conversation as Markdown', icon: Download, group, when: () => !!live(), run: () => download(open()!) })

// ---- The menu of a session: a right click in the sidebar, or "…" in its bar

const row = (session: string) => knownSession(session)?.row
const kept = (session: string) => row(session)?.listing
const snoozed = (session: string) => Date.parse(kept(session)?.snoozedUntil ?? '') > now()

const item = (id: string, group: number, order: number, label: string, icon: typeof Pin, when: (session: string) => boolean, run: (session: string) => void, more: object = {}) =>
  defineMenuItem({ id: `session.menu.${id}`, menu: 'session', group, order, label, icon, when: ({ session }) => when(session), run: ({ session }) => run(session), ...more })

item('rename', 1, 10, 'Rename', Pencil, () => true, (session) => {
  navigate('session', { session })
  useRenaming.setState(session, true)
}, { keys: 'F2', movesFocus: true })
item('pin', 1, 5, 'Pin', Pin, (s) => !!kept(s) && !kept(s)!.pinned, (s) => void updateSession(s, { pinned: true }))
item('unpin', 1, 5, 'Unpin', PinOff, (s) => !!kept(s)?.pinned, (s) => void updateSession(s, { pinned: false }))
const work = (session: string) => !!kept(session)
item('done', 1, 20, 'Mark as done', Check, (s) => work(s) && !kept(s)!.settled, (s) => void updateSession(s, { settled: true }))
item('undone', 1, 20, 'Mark as not done', Undo2, (s) => work(s) && kept(s)!.settled, (s) => void updateSession(s, { settled: false }))
item('snooze', 1, 30, 'Snooze…', Clock3, (s) => work(s) && !snoozed(s), (s) => openOverlay('snooze', { sessions: [s] }), { keys: 'Mod+Shift+H', movesFocus: true })
item('wake', 1, 30, 'Unsnooze', Clock3, (s) => work(s) && snoozed(s), (s) => void updateSession(s, { snoozedUntil: '1970-01-01T00:00:00Z' }))
item('archive', 4, 10, 'Archive', Archive, (s) => !row(s)?.archived, archive)
item('unarchive', 4, 10, 'Restore', ArchiveRestore, (s) => row(s)?.archived === true && canRestore(row(s)), (s) => void updateSession(s, { archived: false }))
item('copy-markdown', 2, 42, 'Copy as Markdown', Copy, (s) => !!liveNow(s), copy, { under: COPY, reads: true })
item('export', 2, 43, 'Download .md', Download, (s) => !!liveNow(s), download, { under: COPY, reads: true })
