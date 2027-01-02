import type { KeyboardEvent } from 'react'
import { ListHead, ListRow, Select } from '@/ui'
import { type ProjectSection, sectionGroups } from './sections'

/** Arrow keys, Home and End move between the pages, as in the list of Settings. */
function move(event: KeyboardEvent<HTMLElement>) {
  if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return
  const rows = [...event.currentTarget.querySelectorAll<HTMLButtonElement>('button')]
  const now = rows.indexOf(document.activeElement as HTMLButtonElement)
  const next = event.key === 'Home' ? 0 : event.key === 'End' ? rows.length - 1 : now + (event.key === 'ArrowDown' ? 1 : -1)
  event.preventDefault()
  rows[Math.max(0, Math.min(rows.length - 1, next))]?.focus()
}

/** The list of a project's pages, beside the page. A narrow window has it as a menu over the page instead. */
export function SectionNav({ shown, local, onPick }: { shown: ProjectSection; local: boolean; onPick(id: string): void }) {
  const groups = sectionGroups(local)
  return (
    <nav aria-label="Project settings" onKeyDown={move} className="scroll-y flex w-52 shrink-0 flex-col gap-1.5 border-r border-border px-2 py-4 @max-3xl:hidden">
      {groups.map(({ name, sections }) => (
        <section key={name} aria-label={name} className="flex flex-col gap-px">
          <ListHead>{name}</ListHead>
          {sections.map((section) => (
            <ListRow key={section.id} label={section.label} selected={section === shown} className="h-7.5! text-sm!" onClick={() => onPick(section.id)} />
          ))}
        </section>
      ))}
    </nav>
  )
}

/** The same list as a menu, for a window too narrow for both. */
export function SectionPick({ shown, local, onPick }: { shown: ProjectSection; local: boolean; onPick(id: string): void }) {
  const options = sectionGroups(local).flatMap(({ sections }) => sections.map(({ id, label }) => ({ value: id, label })))
  return (
    <div className="mb-5 hidden @max-3xl:block">
      <Select label="Project settings page" value={shown.id} options={options} onValueChange={onPick} />
    </div>
  )
}
