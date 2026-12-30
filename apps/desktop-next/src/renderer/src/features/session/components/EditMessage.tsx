import { Plus } from 'lucide-react'
import { Suspense, useRef } from 'react'
import { addFiles, Chips, cloudStop, useFiles } from '@/features/composer'
import { Dictate } from '@/features/dictation'
import { useLive, useServerOf } from '@/models/sessions'
import { Button, IconButton, TextBox } from '@/ui'
import { changeEdit, editDraft, endEdit, sendEdit, useEditing } from '../editing'

/** A sent message, open for changes where it is. */
export function EditMessage({ session }: { session: string }) {
  const edit = useEditing((all) => all[session])
  const files = useFiles(editDraft(session))
  const busy = useLive(session, (s) => s.turn !== undefined)
  const cloud = useServerOf(session) === 'cloud'
  const stop = cloud ? cloudStop(files) : undefined
  const picker = useRef<HTMLInputElement>(null)
  if (!edit) return null
  const going = edit.sending || !!edit.stopping
  // What goes is settled by Send: a file added after it would go nowhere.
  const add = (given: Iterable<File>) => void (!going && addFiles(editDraft(session), [...given]))
  const empty = !edit.text.trim() && !files.length && !edit.files.length
  return (
    <div
      data-drop-zone
      className="flex w-full flex-col gap-2"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault()
        add(e.dataTransfer.files)
      }}
    >
      <div className="rounded-lg bg-card ring-1 ring-ring-panel">
        <Suspense>{files.length > 0 && <Chips draft={editDraft(session)} files={files} cloud={cloud} />}</Suspense>
        <TextBox
          aria-label="Edit this message"
          autoFocus
          rows={2}
          value={edit.text}
          disabled={going}
          onChange={(e) => changeEdit(session, { text: e.target.value })}
          onPaste={(e) => e.clipboardData.files.length > 0 && (e.preventDefault(), add(e.clipboardData.files))}
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              // Changed words stay: the press leaves the field (app/typing.ts).
              if (going || edit.text !== edit.was) return
              e.preventDefault()
              e.stopPropagation()
              endEdit(session)
            } else if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault()
              if (!empty && !stop) void sendEdit(session)
            }
          }}
          className="block max-h-60 w-full resize-none bg-transparent px-3.5 py-2.5 text-foreground outline-none [field-sizing:content]"
        />
        <div className="flex items-center gap-2 px-2 pb-2">
          <IconButton icon={Plus} label="Attach images or files" size="sm" disabled={going} onClick={() => picker.current?.click()} />
          <input ref={picker} type="file" multiple hidden onChange={(e) => (add(e.target.files ?? []), (e.target.value = ''))} />
          <span className="flex-1" />
          <Dictate field={editDraft(session)} disabled={going} />
          <Button size="sm" disabled={edit.sending} onClick={() => endEdit(session)}>
            Cancel
          </Button>
          <Button size="sm" variant="primary" loading={going} disabled={empty || !!stop} onClick={() => void sendEdit(session)}>
            {edit.stopping ? 'Stopping…' : edit.failed || edit.unstopped ? 'Try again' : busy && !edit.sending ? 'Stop and send' : 'Send'}
          </Button>
        </div>
      </div>
      {edit.files.length > 0 && <div className="text-xs text-faint">Attachments stay with this message: {edit.files.map((one) => one.name).join(', ')}</div>}
      {stop && <div role="status" className="text-xs text-muted-foreground">{stop}</div>}
      {edit.unstopped ? (
        <div role="alert" className="text-xs text-destructive">The agent didn&apos;t stop. Your edit is still here, and nothing was replaced.</div>
      ) : (
        busy && !going && <div className="text-xs text-muted-foreground">The agent is still working. It stops before your edit is sent.</div>
      )}
      <div className="pb-2.5 text-xs text-muted-foreground">Sending replaces this message and later replies. Changes already made to files, by commands, in connectors or by pushes aren&apos;t undone.</div>
    </div>
  )
}
