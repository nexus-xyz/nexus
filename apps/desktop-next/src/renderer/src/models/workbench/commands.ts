import { useQuery } from '@tanstack/react-query'
import type { ProjectCommand, Terminal } from '@shared/nexus-kit/protocol/types'
import { queryClient } from '@/services/query'
import { openTool } from '../pane'
import { codeOf } from './server'
import { changeTerminal, isCommand, isOpen, openTerminal, setLayout, terminalLimit } from './terminals'
import { inSession } from '../change'
import { scopedStore } from '../scope'

// The commands of a session's agent, and the ones the person saved for the project.

export type CommandTab = 'active' | 'background' | 'history'

/** The agent's commands: the shared ones, and the records of what it ran with its own tools. */
export const commandsIn = (all: readonly Terminal[], tab: CommandTab): Terminal[] =>
  all
    .filter((t) => isCommand(t) && (tab === 'history' ? !isOpen(t) : isOpen(t) && !!t.background === (tab === 'background')))
    // What waits on the person first, then the newest.
    .sort((a, b) => Number(b.state === 'awaitingUser') - Number(a.state === 'awaitingUser') || b.createdAt.localeCompare(a.createdAt))

export function statusOf(terminal: Terminal): { word: string; tone: 'neutral' | 'info' | 'success' | 'warning' | 'danger' } {
  if (terminal.stopping && isOpen(terminal)) return { word: 'Stopping', tone: 'warning' }
  switch (terminal.state) {
    case 'awaitingUser':
      return { word: 'Needs input', tone: 'warning' }
    case 'providerPending':
      return { word: 'Waiting for the agent', tone: 'neutral' }
    case 'starting':
      return { word: 'Starting', tone: 'info' }
    case 'running':
      return { word: 'Running', tone: 'info' }
    case 'completed':
      if (terminal.exitCode == null) return { word: 'Finished · no exit code', tone: 'neutral' }
      return terminal.exitCode === 0 ? { word: 'Done', tone: 'success' } : { word: `Exit ${terminal.exitCode}`, tone: 'danger' }
    case 'failed':
      return { word: terminal.exitCode != null ? `Exit ${terminal.exitCode}` : 'Failed to start', tone: 'danger' }
    case 'interrupted':
      return { word: 'Stopped', tone: 'neutral' }
    case 'cancelled':
      return { word: 'Cancelled', tone: 'neutral' }
    case 'denied':
      return { word: 'Denied', tone: 'neutral' }
    case 'declined':
      return { word: 'Declined', tone: 'neutral' }
    default:
      return { word: 'Result unknown', tone: 'neutral' }
  }
}

const key = (session: string) => ['workbench', session, 'saved-commands']

/** Without a session, or with `off`, nothing is asked. */
export function useProjectCommands(session: string, off = false) {
  return useQuery({ queryKey: key(session), queryFn: async () => (await inSession(session, 'getProjectCommands', {})).commands, enabled: !!session && !off, retry: false })
}

/** The whole list, which replaces the one before. */
export async function saveProjectCommands(session: string, commands: ProjectCommand[]) {
  const before = queryClient.getQueryData<ProjectCommand[]>(key(session))
  queryClient.setQueryData(key(session), commands)
  try {
    await inSession(session, 'setProjectCommands', { commands })
  } catch (error) {
    queryClient.setQueryData(key(session), before)
    throw error
  }
}

/** How much of a command's line a closed request shows. */
export const PREVIEW = 90

/** The first line of a command that says something, how many lines follow it, and whether that line is all of it. */
export function lineOfCommand(command: string): { line: string; more: number; whole: boolean } {
  const lines = command.replace(/[\r\n]+$/, '').split('\n')
  const first = lines.find((one) => one.trim()) ?? ''
  const whole = lines.length === 1 && !first.includes('\r') && first.length <= PREVIEW
  return { line: first.length > PREVIEW ? `${first.slice(0, PREVIEW)}…` : first, more: lines.length - 1, whole }
}

// ---- Requests: what the person does with a command that waits

/** The text a person is editing, by terminal. Shared, so "Run all" runs what is on screen. */
export const useEdits = scopedStore<Record<string, string | undefined>>(() => ({}))
export const editCommand = (terminal: string, text: string | undefined) => useEdits.setState({ [terminal]: text })

/** The commands a person allowed here, so their end is worth a card. */
export const accepted = new Set<string>()

/** The same request can be open both above the composer and in Commands. */
type Answer = 'run' | 'decline'
export const useSending = scopedStore<Record<string, Answer | undefined>>(() => ({}))

async function answer(session: string, { id, command }: Terminal, kind: Answer) {
  if (useSending.getState()[id]) return
  useSending.setState({ [id]: kind })
  if (kind === 'run') accepted.add(id)
  try {
    const edited = useEdits.getState()[id]
    await changeTerminal(session, id, kind === 'run' ? { kind, command: edited ?? command, expected: command } : { kind })
    editCommand(id, undefined)
  } catch (error) {
    if (kind === 'run') accepted.delete(id)
    throw error
  } finally {
    useSending.setState({ [id]: undefined })
  }
}

export const runCommand = (session: string, command: Terminal) => answer(session, command, 'run')
export const declineCommand = (session: string, command: Terminal) => answer(session, command, 'decline')

/** Runs a saved command in a shell of its own, which the Terminal tool then shows. */
export async function runSaved(session: string, one: { command: string; name?: string }) {
  try {
    const terminal = await openTerminal(session, { command: one.command })
    setLayout(session, (l) => ({ active: terminal.id, groups: [...l.groups, { id: terminal.id, name: one.name, terminals: [terminal.id], direction: 'row' }] }))
    openTool(session, 'terminal')
  } catch (error) {
    throw codeOf(error) === 'terminal_limit' ? new Error(`At most ${terminalLimit(session)} terminals per session. Close one to run another.`) : error
  }
}

// ---- A saved command's own key

/** Whether `event` is the key saved as `shortcut`, such as `Mod+Alt+Shift+KeyR`: the physical key, with those modifiers and no more. */
export function isShortcut(shortcut: string, event: Pick<KeyboardEvent, 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>, mac: boolean): boolean {
  const parts = shortcut.split('+')
  const code = parts.pop()
  const has = (name: string) => parts.includes(name)
  if (!code || event.code !== code || !parts.length) return false
  return event.metaKey === ((mac && has('Mod')) || has('Meta') || has('Cmd')) && event.ctrlKey === ((!mac && has('Mod')) || has('Ctrl')) && event.altKey === has('Alt') && event.shiftKey === has('Shift')
}

/** The key just pressed, as `shortcut` keeps it, or nothing while it is not one: it needs Mod, Alt or Ctrl. */
export function shortcutOf(event: Pick<KeyboardEvent, 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>, mac: boolean): string | undefined {
  const mod = mac ? event.metaKey : event.ctrlKey
  const other = mac ? event.ctrlKey : event.metaKey
  if (/^(Shift|Control|Alt|Meta)(Left|Right)$/.test(event.code) || !(mod || other || event.altKey)) return
  return [mod && 'Mod', other && (mac ? 'Ctrl' : 'Meta'), event.altKey && 'Alt', event.shiftKey && 'Shift', event.code].filter(Boolean).join('+')
}
