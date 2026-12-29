import { useQuery } from '@tanstack/react-query'
import { Check, CircleAlert, Eye } from 'lucide-react'
import { type ReactNode, useMemo } from 'react'
import { followQuote } from '@/models/pdf'
import { useLists, useLive } from '@/models/sessions'
import { useGit } from '@/models/workbench/changes'
import { isPdfPath, prefetchPdfSource, useFilesView } from '@/models/workbench/files'
import { Icon } from '@/ui'
import { Markdown, Marked } from '@/ui/Markdown'
import { drawAnswer } from '../read/answer'
import { askedOf } from '../read/ask'
import { PdfSource } from '../source'
import { checkCitations } from '../read/cite'

const SECRET = `quote-${crypto.randomUUID()}`

/** A finished answer that quotes a PDF. Each quote is looked up in it, and leads to its page. */
export function CitedAnswer({ session, at, text }: { session: string; at: string; text: string }) {
  const place = useLists(({ beside }) => beside.get(session)?.parent) ?? session
  // The file that the question was about, else the one on screen.
  const asked = useLive(session, ({ rows }) => {
    for (let n = rows.findIndex(({ key }) => key === at); n >= 0; n--) {
      const row = rows[n]!
      const path = row.kind === 'user' ? askedOf(row.text) : undefined
      if (path) return path
    }
  })
  const open = useFilesView(place).path
  const folder = useGit(place).data?.folder
  const named = asked ?? (open && isPdfPath(open) ? open : undefined)
  const path = named && folder && named.startsWith(`${folder}/`) ? named.slice(folder.length + 1) : named
  // Read as the session reads any file: what it may not read is not looked up.
  const words = useQuery({
    queryKey: ['pdf-words', place, path],
    enabled: !!path,
    staleTime: Infinity,
    gcTime: 600_000,
    retry: false,
    queryFn: async () => {
      const [file, { wordsOf }] = await Promise.all([prefetchPdfSource(place, path!), import('../file')])
      if (file.cut) throw new Error('The file is too large to search.')
      const source = new PdfSource(file)
      try {
        return wordsOf(await source.whole())
      } finally {
        source.close()
      }
    },
  }).data
  const drawn = useMemo(() => words && drawAnswer(text, checkCitations(text, words.pages.length, (page) => words.pages[page - 1]!, words.labels), SECRET), [words, text])
  const mark = useMemo(
    () => (href: string, children: ReactNode) => {
      const one = drawn?.marks.get(href)
      if (!one) return
      const { found, quote } = one
      if (found.state === 'absent')
        return (
          <span>
            {children} <Note icon={CircleAlert} words="not found in the PDF" />
          </span>
        )
      const sure = found.state === 'verified'
      const go = () => followQuote(session, path!, { page: found.page, words: quote, sure })
      return (
        <>
          {/* A button does not break over lines as words do. */}
          <span
            role="button"
            tabIndex={0}
            data-quote={found.state}
            title={sure ? 'Show in the PDF' : 'Show the page'}
            onClick={go}
            onKeyDown={(event) => {
              if (event.key !== 'Enter' && event.key !== ' ') return
              event.preventDefault()
              go()
            }}
            className="selectable cursor-pointer rounded-xs text-info underline decoration-border underline-offset-2 outline-none hover:decoration-current focus-visible:ring-1 focus-visible:ring-focus"
          >
            {children}
          </span>{' '}
          {sure ? <Icon icon={Check} size={14} role="img" aria-label="Found in the PDF" className="inline align-[-2px] text-success" /> : <Note icon={Eye} words="check on the page" />}
        </>
      )
    },
    [drawn, session, path],
  )
  if (!drawn) return <Markdown text={text} />
  return (
    <Marked value={mark}>
      <Markdown text={drawn.text} />
      {drawn.own && <p className="mt-2 text-xs text-muted-foreground">Text with a bar beside it is the agent&apos;s own. It wasn&apos;t found in the PDF.</p>}
    </Marked>
  )
}
const Note = ({ icon, words }: { icon: typeof Check; words: string }) => (
  <span className="text-xs whitespace-nowrap text-muted-foreground">
    <Icon icon={icon} size={14} className="inline align-[-2px]" /> {words}
  </span>
)
