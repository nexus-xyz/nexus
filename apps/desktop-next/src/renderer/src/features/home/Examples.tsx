import { BookOpen, Bug, ChartColumn, FileText, FlaskConical, Globe } from 'lucide-react'
import { addToDraft } from '@/models/drafts'
import { ListHead, ListRow } from '@/ui'

const STARTERS = [
  [FileText, 'Turn a PDF or a link into a summary doc', 'Turn this into a summary doc: '],
  [ChartColumn, 'Build a small dashboard from a spreadsheet', 'Build a small dashboard from this spreadsheet: '],
  [Globe, 'Make a one-page site for a project', 'Make a one-page site for '],
] as const
const IN_PROJECT = [
  [BookOpen, 'Explain how this project works', 'Explain how this project works, and where I should start reading.'],
  [Bug, 'Find and fix a bug', 'Find the cause of this bug and fix it: '],
  [FlaskConical, 'Add the tests that are missing', 'Look at what changed last, and add the tests that are missing.'],
] as const

export function Examples({ inProject }: { inProject: boolean }) {
  return (
    <section aria-label="Start from an example" className="mt-10 flex flex-col rounded-md in-data-art:bg-cover/85">
      <ListHead>Start from an example</ListHead>
      {(inProject ? IN_PROJECT : STARTERS).map(([icon, label, prompt]) => (
        <ListRow key={label} icon={icon} label={label} onClick={() => addToDraft('home', prompt)} />
      ))}
    </section>
  )
}
