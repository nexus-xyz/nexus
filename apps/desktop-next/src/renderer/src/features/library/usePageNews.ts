import { useQueryClient } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { queriesKey } from './data/api'
import { listen } from './edit/server'

/**
 * What the editors of a page type is shown to its readers at most this often: each time, the page loads anew. A canvas
 * opens where the reader was. Any other page opens at its top, so it does that less.
 */
const LEAST = { canvas: 1_000, page: 5_000 }

interface News {
  page: string
  version: number
  /** What its editors have since that version. */
  sha?: string
}
/**
 * Follows a page while somebody reads its latest version, which is `latest`. 0: nobody knows, as with a share. Answers
 * with a name for what the page has by now that the one who opened it did not get. Undefined: nothing.
 */
export function usePageNews(page: string | undefined, latest: number, isCanvas: boolean): string | undefined {
  const client = useQueryClient()
  const [news, setNews] = useState<News>()
  useEffect(() => {
    if (!page) return
    const over = new AbortController()
    let timer: ReturnType<typeof setTimeout> | undefined
    let next: News | undefined
    let at = 0
    let newest = latest
    const least = isCanvas ? LEAST.canvas : LEAST.page
    const show = () => ((timer = undefined), (at = Date.now()), setNews(next))
    void listen(
      page,
      {
        hears: () => {},
        events: (events) => {
          for (const event of events) {
            if (event.type === 'version') {
              // The first word of a stream is the version there is.
              const first = !newest
              if (event.version <= newest) continue
              newest = event.version
              if (first) continue
              next = { page, version: newest }
              void client.invalidateQueries({ queryKey: ['library'], exact: true })
              void client.invalidateQueries({ queryKey: ['library', 'page', page] })
            } else if (event.type === 'query') {
              void client.invalidateQueries({ queryKey: queriesKey(page) })
              continue
            } else if (event.type === 'preview') next = { page, version: event.version, sha: event.sha }
            else continue
            timer ??= setTimeout(show, Math.max(0, at + least - Date.now()))
          }
        },
      },
      over.signal,
    )
    return () => (clearTimeout(timer), over.abort())
  }, [client, page, latest, isCanvas])
  if (!news || news.page !== page) return undefined
  // A version that the lists know by now has its own name.
  if (latest) return news.version === latest ? news.sha : undefined
  return `${news.version} ${news.sha ?? ''}`
}
