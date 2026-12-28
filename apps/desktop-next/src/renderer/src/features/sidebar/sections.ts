import { groupKey, steppedGroup } from '@shared/view-models'
import { notify } from '@/models/notices'
import { addSection, orderGroups, removeSection, useArrangement, useSidebar } from '@/models/sessions'
import { scopedStore } from '@/models/scope'
import { openWork } from './conversations'

export const useRenamingSection = scopedStore<{ section?: string }>(() => ({}))
/** The project whose name is a field now. */
export const useRenamingProject = scopedStore<{ project?: string }>(() => ({}))

/** A new section, with its name ready to type. Answers its id. */
export function newSection(): string {
  openWork()
  const section = addSection('New section')
  useRenamingSection.setState({ section })
  return section
}

export const sectionName = (section: string) => useArrangement.getState().sections.find(({ id }) => id === section)?.name ?? ''

export function deleteSection(section: string) {
  const name = sectionName(section)
  const undo = removeSection(section)
  notify(`Deleted ${name}`, { action: { label: 'Undo', run: undo } })
}

const listed = () => useSidebar.getState().rail.work.groups.map(groupKey)
export const canStep = (key: string, step: -1 | 1) => steppedGroup(listed(), key, step) !== undefined
export function stepGroup(key: string, step: -1 | 1) {
  const order = steppedGroup(listed(), key, step)
  if (order) orderGroups(order)
}
