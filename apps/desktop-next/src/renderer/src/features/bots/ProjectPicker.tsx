import { ChevronsUpDown } from 'lucide-react'
import { useLists } from '@/models/sessions'
import { cn } from '@/lib/cn'
import { Checkbox, Icon, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import { worksIn } from './rules/draft'

/** The organization's projects, where a bot can work. */
export const useBotProjects = () => useLists((s) => s.projects).filter(({ server }) => server === 'cloud')

/** `picked` may hold projects that this person cannot see: they stay as they are. */
export function ProjectPicker({ picked, onChange }: { picked: readonly string[]; onChange(picked: string[]): void }) {
  const projects = useBotProjects()
  const text = worksIn(projects.filter(({ id }) => picked.includes(id)).map((one) => one.name))
  return (
    <Popover>
      <PopoverTrigger asChild>
        <button type="button" aria-label={`Projects: ${text}`} className="transition-state flex h-8 items-center gap-2 rounded-control bg-field px-2.5 text-left text-sm ring-1 ring-ring-control ring-inset hover:ring-ring-control-hover">
          <span className={cn('min-w-0 flex-1 truncate', !picked.length && 'text-faint')}>{text}</span>
          <Icon icon={ChevronsUpDown} size={14} className="text-icon" />
        </button>
      </PopoverTrigger>
      <PopoverContent className="scroll-y max-h-72 w-72 p-1">
        {projects.map(({ id, name }) => (
          <label key={id} className="flex min-h-8 items-center gap-2 rounded-sm px-2 text-sm hover:bg-hover">
            <Checkbox checked={picked.includes(id)} onCheckedChange={(on) => onChange(on ? [...picked, id] : picked.filter((one) => one !== id))} label={name} />
            <span className="min-w-0 truncate">{name}</span>
          </label>
        ))}
      </PopoverContent>
    </Popover>
  )
}
