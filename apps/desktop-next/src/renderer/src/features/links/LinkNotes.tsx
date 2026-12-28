import { Link, X } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { pickProject } from '@/features/sidebar'
import { platform } from '@/services/platform'
import { Button, Icon, IconButton } from '@/ui'
import { closeNotes as close, useLinkNotes } from './notes'

/** The person's own click opens the dialog, and a second one there clones. */
function clone(repo: string) {
  const use = (project: string) => (useLinkNotes.setState({ notes: [], missing: undefined }), navigate('home', { project }))
  openOverlay('clone-project', { source: repo.startsWith('github.com/') ? repo.slice(11) : `https://${repo}`, onDone: use, onFolder: () => void pickProject().then((id) => id && use(id)) })
}

/** Under the composer: where its text came from, and what of the link was left out. */
export function LinkNotes() {
  const { notes, missing } = useLinkNotes()
  if (!notes) return null
  return (
    <div role="status" className="animate-arrive mt-4 flex items-start gap-3 rounded-md bg-card py-2.5 pr-2 pl-4 text-sm ring-1 ring-ring-panel">
      <Icon icon={Link} className="mt-1 text-icon" />
      <div className="min-w-0 flex-1 py-0.5">
        <p className="text-foreground">This text came from a link. Read it before you send it.</p>
        {notes.map((note) => (
          <p key={note} className="mt-1 break-words text-muted-foreground">
            {note}
          </p>
        ))}
      </div>
      {missing && platform().has.localEngine && (
        <Button size="sm" onClick={() => clone(missing)}>
          Clone it…
        </Button>
      )}
      <IconButton icon={X} label="Close" size="sm" onClick={close} />
    </div>
  )
}
