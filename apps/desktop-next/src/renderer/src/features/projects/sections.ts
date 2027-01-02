// The pages of a project's settings, in the order and groups of its list. Pure: the page puts a view to each id.

export interface ProjectSection {
  /** The `tab` of the address. `general` stays the first page's, so links from before still open it. */
  id: string
  label: string
  group: string
  /** Shown only where the app runs a background service of its own, with folders here. */
  local?: boolean
}

export const SECTIONS: readonly ProjectSection[] = [
  { id: 'general', label: 'Overview', group: 'Project' },
  { id: 'repositories', label: 'Repositories', group: 'Project' },
  { id: 'members', label: 'Members', group: 'Project' },
  { id: 'setup', label: 'Setup', group: 'Cloud machines' },
  { id: 'secrets', label: 'Secrets', group: 'Cloud machines' },
  { id: 'instructions', label: 'Instructions', group: 'Agents' },
  // Kept by this computer's background service, for the project's folders here.
  { id: 'memory', label: 'Memory', group: 'Agents', local: true },
  { id: 'trust', label: 'Trust', group: 'Agents', local: true },
  { id: 'here', label: 'This computer', group: 'Local', local: true },
]

/** The sections this app shows, in groups of the list. */
export function sectionGroups(local: boolean): { name: string; sections: ProjectSection[] }[] {
  const groups: { name: string; sections: ProjectSection[] }[] = []
  for (const section of SECTIONS) {
    if (section.local && !local) continue
    const last = groups.at(-1)
    if (last?.name === section.group) last.sections.push(section)
    else groups.push({ name: section.group, sections: [section] })
  }
  return groups
}

/** The section an address asks for. One it does not know, or one this app doesn't show, opens the first. */
export function sectionOf(tab: string | undefined, local: boolean): ProjectSection {
  const found = SECTIONS.find(({ id }) => id === tab)
  return found && (!found.local || local) ? found : SECTIONS[0]!
}
