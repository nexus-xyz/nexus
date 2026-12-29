import { Clapperboard, X } from 'lucide-react'
import type { FilmNote } from '@/models/film/notes'
import { useNoteProgress } from '@/models/film/notesProgress'
import { noteTime } from '@/models/film/notesText'
import { removeNote } from '@/models/film/notesWrite'
import { Icon, IconButton, Tooltip } from '@/ui'

export function VideoNotes({ session, notes }: { session: string; notes: FilmNote[] }) {
  useNoteProgress(session, notes)
  const waiting = notes.filter((note) => note.state === 'waiting')
  if (!waiting.length) return null
  return (
    <div className="flex flex-col gap-1.5 px-3 pt-2">
      <p className="text-xs text-muted-foreground">
        {waiting.length === 1 ? '1 video note. Send your message to include it.' : `${waiting.length} video notes. Send your message to include them.`}
      </p>
      <ul aria-label="Video notes for your next message" className="flex flex-wrap gap-1.5">
        {waiting.map((note) => {
          const at = noteTime(note)
          return (
            <li key={note.id} className="flex h-7 max-w-full items-center gap-1.5 rounded-md bg-card pr-1 pl-2 text-xs ring-1 ring-ring-control">
              <Icon icon={Clapperboard} size={12} className="text-icon" />
              <Tooltip label={note.text}>
                <span tabIndex={0} className="min-w-0 truncate">
                  {at && at + ': '}<span className="text-muted-foreground">{note.text}</span>
                </span>
              </Tooltip>
              <IconButton size="sm" icon={X} label={at ? 'Remove video note at ' + at : 'Remove video note'} tooltip={false} onClick={() => void removeNote(session, note)} />
            </li>
          )
        })}
      </ul>
    </div>
  )
}
