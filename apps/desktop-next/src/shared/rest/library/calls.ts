import { defineRest, type Rest } from '../api'
import { bool, list, num, obj, query, seg, str, strings, type Obj } from '../read'
import { Gateway, GatewayError } from '../../gateway'
import type { LibraryData, LibraryList, LibraryRow } from '../library'
import { boardOf, docOf, sheetOf } from './preview'

function audience(value: unknown): string {
  const a = obj(value)
  if (!Object.keys(a).length) return 'Only you'
  if (a.kind === 'org') return 'Everyone in the organization'
  if (a.kind === 'external') return 'People outside your organization'
  if (a.kind === 'public') return 'Anyone with the link'
  if (a.kind === 'teams') return strings(a.teams).join(', ') || 'No team'
  const people = strings(a.people)
  return people.length === 0 ? 'Nobody else' : people.length <= 2 ? people.join(', ') : `${people.length} people`
}

const reach = (value: unknown): LibraryRow['reach'] => {
  const { kind, people } = obj(value)
  if (kind === 'org') return 'org'
  if (kind === 'public') return 'link'
  return kind === 'teams' || kind === 'external' || strings(people).length ? 'some' : 'you'
}

const share = (o: Obj): LibraryRow => {
  const author = obj(o.author)
  const page = o.kind === 'page'
  const mine = bool(o.mine)
  const who = str(author.name) || str(author.email) || 'Someone'
  return {
    key: str(o.id),
    id: str(o.id),
    own: false,
    page,
    pageId: page ? str(o.pageId) : '',
    title: str(o.title) || 'Untitled',
    format: page ? str(o.pageFormat) || 'html' : '',
    version: (page ? num(o.pageVersion) : num(o.version)) ?? 0,
    by: mine ? 'You' : bool(o.external) && str(o.organization) ? `${who} · ${str(o.organization)}` : who,
    mine,
    // A list says `external`, one that is read by its id says it as `variant`.
    outside: bool(o.external) || o.variant === 'external',
    revoked: o.status === 'revoked',
    ...(page && !mine && o.pageRole === 'edit' && { edits: true }),
    audience: audience(o.audience),
    reach: reach(o.audience),
    ...(['external', 'public'].includes(str(obj(o.audience).kind)) && { guests: true as const }),
    link: str(o.publicUrl) || str(o.viewerUrl) || str(o.url),
    viewerUrl: str(o.viewerUrl),
    updatedAt: str(o.revokedAt) || str(o.createdAt),
  }
}

const own = (o: Obj): LibraryRow => ({
  key: `page:${str(o.id)}`,
  id: str(o.id),
  own: true,
  page: true,
  pageId: str(o.id),
  title: str(o.title) || 'Untitled',
  format: str(o.format) || 'html',
  version: num(o.latestVersion) ?? 1,
  by: 'You',
  mine: true,
  outside: false,
  revoked: false,
  audience: '',
  reach: 'you',
  link: '',
  viewerUrl: '',
  updatedAt: str(o.updatedAt),
})

const rows = (answer: unknown, key: string, one: (o: Obj) => LibraryRow): LibraryList => ({
  rows: list(obj(answer)[key])
    .filter((o) => str(o.id))
    .map(one),
  next: str(obj(answer).nextCursor),
})

const READ: Record<keyof LibraryData, (rest: Rest, cursor?: string) => Promise<LibraryList>> = {
  withMe: async (rest, cursor) => rows(await rest.get(`/v1/artifacts${query({ scope: 'shared_with_me', limit: 100, cursor })}`), 'artifacts', share),
  byMe: async (rest, cursor) => rows(await rest.get(`/v1/artifacts${query({ scope: 'shared_by_me', status: 'all', limit: 100, cursor })}`), 'artifacts', share),
  pages: async (rest, cursor) => rows(await rest.get(`/v1/pages${query({ limit: 100, cursor })}`), 'pages', own),
}

/** Only these say that a later try may do better. */
const LATER = ['poster_busy', 'rate_limited']
const FIRST_PICTURE = 25_000
/** A Nexus with no maker of pictures says so for the first page, and is not asked again in this window. */
let unpictured = false

export default defineRest<'library'>({
  'library.lists': async (_p, rest) => {
    const [withMe, byMe, pages] = await Promise.all([READ.withMe(rest), READ.byMe(rest), READ.pages(rest)])
    return { withMe, byMe, pages }
  },
  'library.more': ({ list: which, next }, rest) => READ[which](rest, next),
  'library.share': async ({ id }, rest) => {
    try {
      return share(obj(await rest.get(`/v1/artifacts/${seg(id)}`)))
    } catch (error) {
      if (error instanceof GatewayError && (error.status === 404 || error.status === 403)) return null
      throw error
    }
  },
  // The server's picture of a page, or what is in it. Neither runs the page. The source of another organization's page is
  // left alone: Gateway counts a read of it as an open.
  'library.preview': async ({ page, version, format, outside }, rest) => {
    const at = version || 'latest'
    try {
      if (!outside && ['md', 'sheet', 'board'].includes(format)) {
        const source = await rest.get(`/v1/pages/${seg(page)}/versions/${at}/source`)
        if (format === 'sheet') return sheetOf(source)
        if (format === 'board') return boardOf(source)
        return docOf(typeof source === 'string' ? source : JSON.stringify(source))
      }
      if (format === 'sheet' || format === 'board' || unpictured || !(rest instanceof Gateway)) return null
      const { data, headers } = await rest.file(`/v1/pages/${seg(page)}/versions/${at}/poster`, FIRST_PICTURE)
      const type = headers.get('content-type')?.split(';')[0] ?? ''
      return /^image\/(webp|png|jpeg)$/.test(type) ? { kind: 'picture', src: `data:${type};base64,${data}` } : null
    } catch (error) {
      if (error instanceof GatewayError && error.code === 'poster_not_configured') unpictured = true
      if (error instanceof GatewayError && error.status && !LATER.includes(error.code ?? '')) return null
      throw error
    }
  },
  'library.frame': async ({ kind, id, version, live }, rest) => {
    const answer = obj(await rest.get(kind === 'page' ? `/v1/pages/${seg(id)}/versions/${live ? 'live' : (version ?? 'latest')}/frame` : `/v1/artifacts/${seg(id)}/frame`))
    return { url: str(answer.url), title: str(answer.title), version: num(answer.version), page: str(answer.pageId) || undefined }
  },
  'library.markdown': async ({ id }, rest) => str(await rest.get(`/v1/artifacts/${seg(id)}.md`)),
  'library.stopSharing': async ({ id }, rest) => {
    await rest.delete(`/v1/artifacts/${seg(id)}`)
  },
  'library.deletePage': async ({ id }, rest) => {
    await rest.delete(`/v1/pages/${seg(id)}`)
  },
})
