import { useState } from 'react'
import { MoreHorizontal, Pencil, Play, Plus, Trash2 } from 'lucide-react'
import type { ProjectCommand } from '@shared/nexus-kit/protocol/types'
import { confirm } from '@/features/settings'
import { failed } from '@/models/notices'
import { runSaved, saveProjectCommands, useProjectCommands } from '@/models/workbench/commands'
import { sayError } from '@/models/workbench/server'
import { Chevron, IconButton, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import { EditCommand } from './EditCommand'

/** The commands saved for this project. Each runs in a shell of its own. */
export function Saved({ session }: { session: string }) {
  const list = useProjectCommands(session)
  const [open, setOpen] = useState(false)
  const [editing, setEditing] = useState<ProjectCommand | 'new'>()
  const commands = list.data ?? []

  const run = (one: ProjectCommand) => runSaved(session, one).catch(failed("The command didn't start"))
  const save = (next: ProjectCommand[]) => saveProjectCommands(session, next).catch(failed("Couldn't save the commands"))

  return (
    <section aria-label="Saved commands" className="shrink-0 border-b border-border">
      <div className="flex h-8 items-center gap-1 px-2 phone:h-11">
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="touch flex min-w-0 flex-1 items-center gap-1 text-left text-xs font-medium text-muted-foreground">
          <Chevron open={open} className="text-faint" />
          Saved commands
        </button>
        <IconButton size="sm" icon={Plus} label="Add a command" disabled={!list.data} onClick={() => setEditing('new')} />
      </div>
      {open && (
        <ul className="scroll-y max-h-40 overflow-y-auto pb-1">
          {list.error && <li className="px-3 py-1 text-xs text-muted-foreground">{sayError(list.error)}</li>}
          {list.data && !commands.length && <li className="px-3 py-1 text-xs text-muted-foreground">None yet. Save commands you run often, such as your tests.</li>}
          {commands.map((one) => (
            <li key={one.id} className="flex items-center gap-2 px-2 hover:bg-hover">
              <IconButton size="sm" icon={Play} label={`Run ${one.name}`} onClick={() => void run(one)} />
              <span className="shrink-0 text-sm">{one.name}</span>
              <code className="min-w-0 flex-1 truncate text-xs text-muted-foreground" title={one.command}>
                {one.command}
              </code>
              <Menu>
                <MenuTrigger asChild>
                  <IconButton size="sm" icon={MoreHorizontal} label={`More for ${one.name}`} tooltip={false} />
                </MenuTrigger>
                <MenuContent align="end">
                  <MenuItem icon={Pencil} movesFocus onSelect={() => setEditing(one)}>
                    Edit
                  </MenuItem>
                  <MenuItem
                    icon={Trash2}
                    destructive
                    movesFocus
                    onSelect={() => confirm({ title: `Delete “${one.name}”?`, action: 'Delete', danger: true, run: () => saveProjectCommands(session, commands.filter((c) => c.id !== one.id)) })}
                  >
                    Delete…
                  </MenuItem>
                </MenuContent>
              </Menu>
            </li>
          ))}
        </ul>
      )}
      {editing && (
        <EditCommand
          had={editing === 'new' ? undefined : editing}
          others={commands.filter((c) => editing === 'new' || c.id !== editing.id)}
          onClose={() => setEditing(undefined)}
          onSave={(next) => {
            setEditing(undefined)
            setOpen(true)
            void save(commands.some((c) => c.id === next.id) ? commands.map((c) => (c.id === next.id ? next : c)) : [...commands, next])
          }}
        />
      )}
    </section>
  )
}
