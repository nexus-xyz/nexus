import { menusChanged } from '@/models/registry'
import { onScopeReset } from '@/models/scope'
import { useLists } from '@/models/sessions'
import { call, platform } from '@/services/platform'

// The trust row of a project's menu, as the GPUI app has it (apps/desktop/src/workspace/project_trust_row.rs): a person
// can always trust a project whose sessions are refused with `project_untrusted`. The session card asks only when the
// folder's own settings would turn something on, so a folder without any, such as one that holds several repositories,
// never asks there, yet its sessions start nothing until it is trusted (crates/nexus-workbench/src/linked/caller_trust.rs).
//
// The engine keeps one answer per folder of this computer. A Gateway project in the sidebar stands for the folders the
// sidebar shows under it (`joined.aliases`): the row reads each one's answer, offers Trust while one of them is not
// trusted (never answered, or Don't trust), and writes to each. A folder whose answer is not known yet counts for
// nothing: the menu must not offer what it can't say is needed.
//
// Only what the menu's `when` reads is here, in the first load. Writing, watching and carrying to the cloud come when
// they are used (trustActions.ts).

/** The folders of this computer whose sessions the menu of `project` speaks for. */
export function foldersOf(project: string): string[] {
  if (!platform().has.localEngine) return []
  const { projects, joined } = useLists.getState()
  const found = projects.find(({ id }) => id === project)
  if (found?.server === 'local') return [project]
  if (found?.server !== 'cloud') return []
  return [...joined.aliases].filter(([, to]) => to === project).map(([folder]) => folder)
}

/** Each folder's answer, as last read: true, false (Don't trust) or null (never answered). */
export const answers = new Map<string, boolean | null>()
const reading = new Set<string>()
onScopeReset(() => {
  answers.clear()
  reading.clear()
})

/** What follows a changed answer once trustActions.ts is loaded: a check of the cloud copies. */
let answered = () => {}
export const whenAnswered = (then: () => void) => {
  answered = then
}

/** Keeps a folder's answer, or forgets it (undefined); a menu that is open draws again when that changes it. */
export function answer(folder: string, trusted: boolean | null | undefined) {
  if (answers.get(folder) === trusted && answers.has(folder) === (trusted !== undefined)) return
  if (trusted === undefined) answers.delete(folder)
  else answers.set(folder, trusted)
  menusChanged()
  answered()
}

export function read(folder: string) {
  if (reading.has(folder)) return
  reading.add(folder)
  call('local.folder', { project: folder }).then(
    ({ trusted }) => answer(folder, trusted),
    () => answer(folder, undefined),
  ).finally(() => reading.delete(folder))
}

/** Whether the menu of `project` offers Trust project. Each look reads the answers again, for the next one. */
export function needsTrust(project: string): boolean {
  const folders = foldersOf(project)
  const untrusted = folders.some((folder) => answers.has(folder) && answers.get(folder) !== true)
  for (const folder of folders) read(folder)
  return untrusted
}

/** Whether the menu of `project` offers Untrust project: each of its folders here answered Trust. */
export function allTrusted(project: string): boolean {
  const folders = foldersOf(project)
  return folders.length > 0 && folders.every((folder) => answers.get(folder) === true)
}
