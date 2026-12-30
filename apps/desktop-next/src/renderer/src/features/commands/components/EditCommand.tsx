import { useState } from 'react'
import type { ProjectCommand } from '@shared/nexus-kit/protocol/types'
import { keysLabel } from '@/models/keys'
import { shortcutOf } from '@/models/workbench/commands'
import { platform } from '@/services/platform'
import { Button, Dialog, FieldLabel, Input } from '@/ui'

/** A command saved for a project: its name, what it runs and its keys. `others`: the project's other ones. */
export function EditCommand({ had, others, onClose, onSave }: { had?: ProjectCommand; others: readonly ProjectCommand[]; onClose(): void; onSave(command: ProjectCommand): void }) {
  const [name, setName] = useState(had?.name ?? '')
  const [command, setCommand] = useState(had?.command ?? '')
  const [shortcut, setShortcut] = useState(had?.shortcut ?? '')
  const used = others.some((one) => one.name.toLowerCase() === name.trim().toLowerCase())
  const keyTaken = !!shortcut && others.some((one) => one.shortcut === shortcut)
  const ready = !!name.trim() && !!command.trim() && !used && !keyTaken
  const submit = () => ready && onSave({ id: had?.id ?? crypto.randomUUID(), shortcut: shortcut || undefined, name: name.trim(), command: command.trim() })
  const press = (e: React.KeyboardEvent) => {
    if (e.key === 'Tab' || e.key === 'Escape' || e.key === 'Enter') return
    e.preventDefault()
    if (e.key === 'Backspace' || e.key === 'Delete') return setShortcut('')
    const next = shortcutOf(e.nativeEvent, platform().os === 'mac')
    if (next) setShortcut(next)
  }
  return (
    <Dialog
      open
      onOpenChange={onClose}
      title={had ? 'Edit command' : 'Add a command'}
      description="Everyone who works in this project on this computer sees it."
      footer={
        <>
          <Button onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!ready} onClick={submit}>
            Save
          </Button>
        </>
      }
    >
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault()
          submit()
        }}
      >
        <FieldLabel label="Name" error={used ? 'Another command has this name.' : undefined}>
          <Input autoFocus aria-invalid={used} value={name} onChange={(e) => setName(e.target.value)} placeholder="Tests" maxLength={48} />
        </FieldLabel>
        <FieldLabel label="Command">
          <Input value={command} onChange={(e) => setCommand(e.target.value)} placeholder="npm test" className="font-mono" />
        </FieldLabel>
        <FieldLabel label="Shortcut" hint="Press the keys. Backspace clears it." error={keyTaken ? 'Another command uses this shortcut.' : undefined}>
          <Input aria-invalid={keyTaken} value={shortcut ? keysLabel(shortcut.replace(/Key|Digit/g, '')) : ''} onKeyDown={press} onChange={() => {}} placeholder="None" />
        </FieldLabel>
        <button type="submit" hidden />
      </form>
    </Dialog>
  )
}
