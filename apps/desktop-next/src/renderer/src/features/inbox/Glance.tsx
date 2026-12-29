import { cn } from '@/lib/cn'
import { PageCover } from '@/features/library'
import { DiffLines, type Edit, type Outcome, source } from '@/features/session'
import { Markdown } from '@/ui/Markdown'

/** What there is to see of a session's last turn, the most telling first. */
export const sightOf = ({ pages, picture, edits }: Outcome): 'page' | 'picture' | 'change' | 'words' => (pages.length ? 'page' : picture ? 'picture' : edits.length ? 'change' : 'words')

/** Of a change as many lines as the largest card has room for. */
const LINES = 16
const fileOf = (path: string) => path.split('/').slice(-2).join('/')

const sizeOf = ({ input }: Edit) => JSON.stringify(input).length

/** The picture of a card: the page that the agent made, what it saw, what it changed, or else its words. */
export function Glance({ outcome, className }: { outcome: Outcome | undefined; className?: string }) {
  const sight = outcome && sightOf(outcome)
  // The largest change says the most. The last one is often a line in a list of files.
  const edit = outcome?.edits.reduce<Edit | undefined>((most, one) => (most && sizeOf(most) >= sizeOf(one) ? most : one), undefined)
  return (
    <span aria-hidden inert className={cn('pointer-events-none block overflow-hidden bg-well text-left select-none', className)}>
      {outcome && (
        <span className="animate-fade block size-full">
          {sight === 'page' ? (
            <PageCover id={outcome.pages.at(-1)!.id} title={outcome.pages.at(-1)!.title} />
          ) : sight === 'picture' ? (
            <img src={source(outcome.picture!)} alt="" className="block size-full object-cover object-top" />
          ) : sight === 'change' ? (
            <span className="flex size-full flex-col">
              <span className="shrink-0 truncate px-4 pt-3 pb-2 text-xs text-faint">{fileOf(edit!.path)}</span>
              <span className="block min-h-0 overflow-hidden font-mono text-xs leading-5">
                <DiffLines input={edit!.input} most={LINES} />
              </span>
            </span>
          ) : (
            <span className="block size-full overflow-hidden bg-card px-5 py-4 mask-b-from-60%">
              <Markdown text={outcome.answer} />
            </span>
          )}
        </span>
      )}
    </span>
  )
}
