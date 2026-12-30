import { useState } from 'react'
import { useCanSendNote } from '@/models/film/notes'
import { sendNoteNow } from '@/models/film/notesSend'
import { noteTime, where } from '@/models/film/notesText'
import { saveWriting, useWritingNote } from '@/models/film/notesWrite'
import { keyCaps } from '@/models/keys'
import { failed, notify } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { Button, Keys, Textarea } from '@/ui'

export function NoteBox({ session, onClose }: { session: string; onClose(): void }) {
  const writing = useWritingNote((all) => all[session])
  const allowed = useCanSendNote((all) => all[session])
  const [busy, setBusy] = useState(false)
  if (!writing) return null
  const note = writing
  const label = 'Video note at ' + where(note)
  const scene = note.scene || note.composition
  const picked = note.element?.text.trim()
  const heading = [noteTime(note), scene, picked !== scene && picked].filter(Boolean).join(' · ')
  const close = () => {
    if (useWritingNote.getState()[session]?.id !== note.id) return
    useWritingNote.setState({ [session]: undefined })
    onClose()
  }
  async function save(now: boolean) {
    if (busy || !note.text.trim()) return
    setBusy(true)
    const same = samePerson()
    try {
      const saved = await saveWriting(session)
      if (!saved || !same()) return
      // The person may have begun another note by now.
      if (!useWritingNote.getState()[session]) onClose()
      if (now) {
        const sent = await sendNoteNow(session, saved).catch(failed("Couldn't send the video note"))
        if (sent === false && same()) notify("Couldn't send now. The note is with your next message.", { tone: 'error' })
      }
    } catch (error) {
      if (same()) failed("Couldn't save the video note")(error)
    } finally {
      setBusy(false)
    }
  }
  return (
    <div
      key={note.id}
      className="flex flex-col gap-2"
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || event.nativeEvent.isComposing) return
        if (!busy) close()
        event.preventDefault()
        event.stopPropagation()
      }}
    >
      <div className="truncate text-xs text-muted-foreground">{heading}</div>
      <Textarea
        autoFocus
        aria-label={label}
        placeholder="What should change?"
        value={note.text}
        readOnly={busy}
        onChange={(event) => useWritingNote.setState({ [session]: { ...note, text: event.target.value } })}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing || event.key !== 'Enter' || event.shiftKey) return
          const now = event.metaKey || event.ctrlKey
          if (!now || allowed) void save(now)
          event.preventDefault()
          event.stopPropagation()
        }}
        className="min-h-14 text-sm"
      />
      <div className="text-xs text-muted-foreground">
        <Keys small caps={keyCaps('Enter')} /> adds. <Keys small caps={keyCaps('Mod+Enter')} /> sends now.
      </div>
      <div className="flex items-center gap-1.5">
        <Button size="sm" variant="ghost" disabled={busy} onClick={close}>Cancel</Button>
        <div className="flex-1" />
        <Button size="sm" variant="ghost" disabled={busy || !allowed || !note.text.trim()} onClick={() => void save(true)}>Send now</Button>
        <Button size="sm" variant="primary" disabled={busy || !note.text.trim()} onClick={() => void save(false)}>Add</Button>
      </div>
    </div>
  )
}
