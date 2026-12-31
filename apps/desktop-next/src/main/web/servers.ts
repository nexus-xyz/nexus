import { fetchOutside } from '../artifactNet'
import type { WebServer } from '@shared/contract'
import { loopback } from './rules'

// Which servers of this computer answer. Only loopback addresses are ever tried.

const MOST = 8
export async function servers(urls: unknown): Promise<WebServer[]> {
  if (!Array.isArray(urls)) return []
  const hrefs = [...new Set(urls.map((url) => loopback(url)?.href).filter((href) => href !== undefined))].slice(0, MOST)
  return (await Promise.all(hrefs.map(probe))).filter((server) => server !== null)
}

async function probe(url: string): Promise<WebServer | null> {
  try {
    const answer = await fetchOutside(url, { signal: AbortSignal.timeout(1_500), redirect: 'manual', credentials: 'omit' })
    const html = answer.headers.get('content-type')?.includes('text/html') ? await start(answer) : ''
    void answer.body?.cancel().catch(() => {})
    const title = /<title[^>]*>([^<]{1,200})/i.exec(html)?.[1]?.trim()
    return { url, title: title || null }
  } catch {
    // A redirect cannot be read, but it is an answer.
    return null
  }
}
async function start(answer: Response): Promise<string> {
  const reader = answer.body?.getReader()
  let html = ''
  const decoder = new TextDecoder()
  while (reader && html.length < 32_000 && !/<\/title>/i.test(html)) {
    const { done, value } = await reader.read()
    if (done) break
    html += decoder.decode(value, { stream: true })
  }
  reader?.releaseLock()
  return html
}
