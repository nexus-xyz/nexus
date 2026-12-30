import { FileText, X } from 'lucide-react'
import { splitRefs } from '@/lib/artifactRefs'
import { cn } from '@/lib/cn'
import { readDraft } from '@/models/drafts'
import { Icon, IconButton, Spinner } from '@/ui'
import { type Attachment, cloudRefusal, removeFile, sizeText } from './files'

/** The files of the message, over its text. `cloud`: it goes to a cloud session, which does not take every file. */
export function Chips({ draft, files: given, cloud }: { draft: string; files: readonly Attachment[]; cloud?: boolean }) {
  const { refs } = splitRefs(readDraft(draft))
  const files = given.map((one) => ({
    ...one,
    // The upload keeps its id so removing a reference still finds its source.
    name: one.name.replace(/ \(([^()]+)\)(?=\.(?:md|txt)$)/, (suffix, id: string) => refs.some((ref) => ref.id === id) ? ' (source)' : suffix),
    no: cloud ? cloudRefusal(one) : undefined,
  }))
  return (
    <ul aria-label="Attached files" className="scroll-y flex max-h-[min(124px,20vh)] flex-wrap gap-1.5 px-3 pt-3">
      {files.map((one) => (
        <li key={one.id} className={cn('animate-fade flex h-11 items-center gap-2 rounded-control bg-well py-1 pr-1 pl-1.5 text-xs', one.no ? 'max-w-full' : 'max-w-64', (one.no || one.error) && 'ring-1 ring-destructive ring-inset')} title={one.no ? `${one.name}: ${one.no}` : (one.error ?? one.name)}>
          {one.preview ? <img src={one.preview} alt="" className="size-8 shrink-0 rounded-sm object-cover" /> : <Icon icon={FileText} size={16} className="mr-1 ml-2 shrink-0 text-icon" />}
          <span className="flex min-w-0 flex-col">
            <span className="fade-end text-foreground">{one.name}</span>
            <span className={cn('fade-end', one.no || one.error ? 'text-destructive' : 'text-faint')}>{one.no ? one.no : one.error ? (one.file ? 'Not uploaded' : 'No longer available') : sizeText(one.size)}</span>
          </span>
          {one.uploading ? <Spinner size={14} className="mx-1" /> : <IconButton icon={X} label={`Remove ${one.name}`} size="sm" tooltip={false} onClick={() => removeFile(draft, one.id)} />}
        </li>
      ))}
    </ul>
  )
}
