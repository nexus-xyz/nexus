import { readFileSync } from 'node:fs'
import { canvasOf, DECK_SOURCE, DESIGN_SOURCE } from '../canvas'
import { SHEET_SOURCE, sheetPage } from '../sheet'
import { boardPage, boardText } from '../whiteboard'
import { START } from '../data'
import { Bytes, part, Refused, type Routes } from '../routes'
import type { World } from '../world'
import { emptyChat } from './ask'
import { chatShare, endChatShare } from './chat'

const BORN = Date.now()
const ago = (hours: number) => new Date(START + Date.now() - BORN - hours * 3_600_000).toISOString()
const share = (id: string, title: string, hours: number, extra: object = {}) => ({ id, kind: 'page', pageId: `pag_${id}`, pageFormat: 'html', title, author: { name: 'Ana Lima', email: 'ana@example.com' }, mine: false, external: false, status: 'active', audience: { kind: 'org' }, createdAt: ago(hours), ...extra })
const withMe = () => [share('art_1', 'Launch plan', 3, { pageFormat: 'md', pageRole: 'edit' }), share('art_2', 'Why sign-up is slow', 40, { kind: 'chat', version: 3, pageId: undefined, pageFormat: undefined, messages: [{ id: 'm1', role: 'user', content: 'why does sign-up take 8 seconds?', createdAt: ago(41) }, { id: 'm2', role: 'assistant', status: 'complete', content: 'The welcome email is sent before the reply. Send it after.\n\n```ts\nawait reply(res)\nvoid send(email)\n```', createdAt: ago(41) }] })]
const byMe = () => [share('art_3', 'Spend dashboard', 8, { mine: true, author: { name: 'Sam Example' }, publicUrl: 'https://nexus.example/a/tok', audience: { kind: 'public' } })]
/** A colleague's link for people outside: Gateway reads it by its id and lists it for nobody else. */
const unlisted = (world: World) => part(world, 'unlisted', () => [share('art_9', 'Press kit', 30, { variant: 'member', author: { name: 'Jonas Weber' }, audience: { kind: 'external', people: ['kim@partner.example'] } })])
/** The shares of pages that go somewhere: the person's own, and a colleague's. */
export const pageShares = (world: World) => [...part(world, 'sharedByMe', byMe), ...unlisted(world)]
interface FakePage {
  id: string
  title: string
  format: string
  latestVersion: number
  updatedAt: string
  /** The server's picture of it: a file of ../posters. */
  poster?: string
}
const pages = (): FakePage[] => [
  { id: 'pag_art_3', title: 'Spend dashboard', format: 'html', latestVersion: 4, updatedAt: ago(7), poster: 'spend' },
  { id: 'pag_board', title: 'Onboarding flow', format: 'board', latestVersion: 1, updatedAt: ago(90) },
  { id: 'pag_sheet', title: 'Team costs', format: 'sheet', latestVersion: 1, updatedAt: ago(120) },
]
// A data: address stands in for the separate origin that real frames come from. The scripts say to the window around
// them what the pages host's own do: a marked passage, and the pins of a board's Comment tool.
/** The first word of every page of the pages host (its `LOADED_SCRIPT`). */
const LOADED = `if(parent!==window)parent.postMessage({nexusFrame:1,type:"loaded"},"*")`
/** What its picture script does in a frame of that name, with the title alone. */
const PICTURE = `if(name==="nexus-picture")onload=()=>{const c=document.createElement("canvas");c.width=960;c.height=600;const p=c.getContext("2d");p.fillStyle="#fff";p.fillRect(0,0,960,600);p.fillStyle="#111";p.font="600 40px system-ui";p.fillText(document.querySelector("h1")?.textContent||"",48,90);p.fillStyle="#0a66ff";[180,120,260,210,90].forEach((h,i)=>p.fillRect(48+i*175,520-h,150,h));parent.postMessage({nexusFrame:1,type:"picture",src:c.toDataURL("image/webp")},"*")}`
const SELECT = "document.addEventListener('selectionchange',()=>{const s=getSelection(),q=String(s);if(!q)return parent.postMessage({nexusDesign:1,type:'select'},'*');const r=s.getRangeAt(0),b=r.getBoundingClientRect();parent.postMessage({nexusDesign:1,type:'select',quote:q,prefix:r.startContainer.textContent.slice(0,r.startOffset),suffix:r.endContainer.textContent.slice(r.endOffset),rect:{x:b.x,y:b.y,w:b.width,h:b.height}},'*')})"
const BOARD = "const b=document.querySelector('[data-board]'),say=m=>parent.postMessage({nexusDesign:1,...m},'*');b.onclick=e=>{const r=b.getBoundingClientRect();if(e.target.dataset.pin)return say({type:'pin-open',id:e.target.dataset.pin});say({type:'pin',pin:{board:'Welcome',x:Math.round(e.clientX-r.x),y:Math.round(e.clientY-r.y),tag:'div',layer:e.target.dataset.layer||'Card'}})};addEventListener('message',e=>{if(e.data.type!=='pins')return;document.querySelectorAll('[data-pin]').forEach(p=>p.remove());for(const p of e.data.pins){const d=document.createElement('button');d.dataset.pin=p.id;d.textContent=p.n;d.style.cssText='position:absolute;left:'+(p.x-11)+'px;top:'+(p.y-11)+'px;width:22px;height:22px;border-radius:11px;border:0;color:#fff;background:'+(p.id===e.data.active?'#0a66ff':'#333');b.append(d)}});document.addEventListener('keydown',e=>e.key==='Escape'&&say({type:'escape'}));document.querySelector('[data-full]').onclick=()=>say({type:'fullscreen'});document.querySelector('[data-ask]').onclick=()=>say({type:'board',ask:'variants',board:'Welcome'});say({type:'ready',artboards:['Welcome','Invite']})"
// The app puts this in when the person picks a part of the page (src/main/pointing.ts). It cannot reach a data: frame here.
const POINTING = readFileSync(new URL('../../../src/shared/page-pointing.js', import.meta.url), 'utf8')
const BARS = [62, 48, 91, 70, 34].map((h, i) => `<div style="flex:1;height:${h * 1.6}px;background:${i === 2 ? '#0a66ff' : '#c9d7ee'};border-radius:4px"></div>`).join('')
const bodyOf = (title: string, version: number, format: string) =>
  format === 'board'
    ? `<div data-board style="position:relative;width:300px;height:420px;margin:24px auto;border:1px solid #ddd;border-radius:16px;padding:28px;box-sizing:border-box"><h1 data-layer="Title" style="font-size:22px">Welcome to Acme</h1><p data-layer="Intro">Bring your team in three steps.</p><div data-layer="Start button" style="background:#111;color:#fff;border-radius:8px;padding:12px;text-align:center">Start</div></div><p style="text-align:center"><button data-full>Full view</button> <button data-ask>3 variants</button></p><script>${BOARD}</script>`
    : `<h1 style="font-size:24px;margin:0 0 4px">${title}</h1><p style="color:#666;margin:0 0 20px">November 2026, version ${version}</p>${version > 4 ? '<h2 style="font-size:16px">By team</h2>' : ''}<div style="display:flex;gap:12px;align-items:flex-end;height:160px">${BARS}</div><p id="words">Spend went up by 12% this month, most of it in the last week.</p><button style="font:inherit;padding:6px 14px">Set a budget</button><script>${SELECT}</script><script>${POINTING}</script>`
/** What people wrote in a page here, by version, and what its editors typed since the last. */
const written = (world: World, id: string) => part(world, `text:${id}`, (): { versions: Record<number, string>; typed?: string } => ({ versions: {} }))
/** A page's source: what somebody wrote, or what it had from the start. */
export function textOf(world: World, id: string, version: number): string {
  const mine = written(world, id).versions[version]
  if (mine !== undefined) return mine
  const page = insideOf(world, id)
  if (page.format === 'md') return DOC(page.title)
  if (page.format === 'board') return WHITEBOARD
  if (page.format === 'sheet') return SHEET_SOURCE
  if (id === 'pag_design') return DESIGN_SOURCE
  if (id === 'pag_deck') return DECK_SOURCE
  return `<h1 style="font-size:24px;margin:0 0 4px">${page.title}</h1>\n<p style="color:#666;margin:0 0 20px">November 2026</p>\n${version > 4 ? '<h2 style="font-size:16px">By team</h2>\n' : ''}<div style="display:flex;gap:12px;align-items:flex-end;height:160px">\n${BARS.replaceAll('</div>', '</div>\n')}</div>\n<p>Spend went up by 12% this month, most of it in the last week.</p>\n<button style="font:inherit;padding:6px 14px">Set a budget</button>\n`
}
export function writeText(world: World, id: string, text: string) {
  const page = insideOf(world, id)
  page.latestVersion++
  const here = written(world, id)
  here.versions[page.latestVersion] = text
  here.typed = undefined
}
export const typedText = (world: World, id: string, text: string) => void (written(world, id).typed = text)
export const pageNow = (world: World, id: string) => insideOf(world, id)
/** Enough of Markdown for a page to look like one. */
const drawn = (text: string, format: string) =>
  format === 'board' ? boardPage(text) : format === 'sheet' ? sheetPage(text) : format !== 'md'
    ? text
    : text
        .split(/\n{2,}/)
        .map((block) => (/^#/.test(block) ? block.replace(/^(#+) (.*)$/s, (_, marks: string, words: string) => `<h${marks.length}>${words}</h${marks.length}>`) : /^- /.test(block) ? `<ul>${block.replace(/^- (.*)$/gm, '<li>$1</li>')}</ul>` : `<p>${block}</p>`).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>'))
        .join('')
const frameOf = (inside: string) => {
  const canvas = canvasOf(inside)
  return { url: `data:text/html,${encodeURIComponent(`<!doctype html><meta charset="utf-8"><script>${LOADED};${PICTURE}</script>${canvas ? `<body>${canvas}` : `<body style="font:15px system-ui;margin:32px;background:#fff;color:#111">${inside}<script>${SELECT}</script>`}`)}` }
}
const frame = (title: string, version = 1, format = 'html') => ({ title, url: `data:text/html,${encodeURIComponent(`<!doctype html><meta charset="utf-8"><script>${LOADED};${PICTURE}</script><body style="font:15px system-ui;margin:32px;background:#fff;color:#111">${bodyOf(title, version, format)}<p style="color:#888;font-size:12px" id="out"></p><script>document.getElementById('out').append('Scripts run; the app is out of reach: ' + (window.origin === 'null'))</script>`)}` })
/** A page of the person's own, without a version yet. */
export function newPage(world: World, title: string, format: string): string {
  const all = part(world, 'pages', pages)
  const id = `pag_new${all.length}`
  all.unshift({ id, title, format, latestVersion: 0, updatedAt: ago(0) })
  return id
}
/** What the agent's page tool does: one version more. */
export function writeVersion(world: World, id: string) {
  const page = pageOf(world, id)
  page.latestVersion++
  return { page: { id, title: page.title }, version: { version: page.latestVersion } }
}

type Comment = { quote?: string; prefix?: string; suffix?: string; pin?: object; version: number; id: string; threadId?: string; author: string; mine: boolean; body: string; createdAt: string; resolvedAt?: string }
const commentsOf = (world: World, page = '') =>
  part(world, `comments:${page}`, (): Comment[] => (page === 'pag_board' ? [{ id: 'cmt_b', author: 'Ana Lima', mine: false, version: 1, body: 'Say what the three steps are?', pin: { board: 'Welcome', x: 60, y: 96, layer: 'Intro' }, createdAt: ago(5) }] : page === 'pag_art_3' ? [{ id: 'cmt_1', author: 'Ana Lima', mine: false, version: 4, body: 'Can we split this by team?', createdAt: ago(2) }] : []))
const pageOf = (world: World, id?: string) => {
  const page = part(world, 'pages', pages).find((p) => p.id === id)
  if (!page) throw new Refused(404, 'not_found', 'This page is gone.')
  return page
}

/** A part of a list, and where the next begins, as Gateway gives them. */
function partOf<T>(name: string, all: readonly T[], query: URLSearchParams) {
  const [from, most] = [Number(query.get('cursor') ?? 0), Number(query.get('limit') ?? 50)]
  if (most > 100) throw new Refused(400, 'invalid_request', 'The limit is 1 to 100.')
  return { [name]: all.slice(from, from + most), ...(from + most < all.length && { nextCursor: String(from + most) }) }
}

const DOC = (title: string) => `# ${title}\n\nWe open to everyone on **3 March**. Until then forty teams use it, and we fix what they find in the order they find it.\n\n## What has to be true\n\n- A new person makes something in the first five minutes\n- Nothing they typed is ever lost\n- Support answers within a day\n\n## Who does what\n\n| Part | Who | By |\n| --- | --- | --- |\n| Start page | Ana | 12 Jan |\n| Prices | Jonas | 20 Jan |\n| Help | Mei | 2 Feb |\n\nEach Friday we look at what came in and drop what does not matter.\n\n> The first version is for people we can call.\n\n## After the launch\n\nTwo quiet weeks, then the phone.`
const shape = (type: string, x: number, y: number, w: number, h: number, z: string, color: string, text: string, extra: object = {}) => ({ type, x, y, w, h, z, color, text, fill: 'tint', size: 'm', ...extra })
const line = (from: string, to: string, z: string) => ({ type: 'connector', from: { shape: from }, to: { shape: to }, z, color: 'gray', arrows: 'end' })
const WHITEBOARD = boardText({ shapes: { t: shape('text', 0, -70, 500, 40, 'a', 'ink', 'From the invitation to the first session', { size: 'l' }), a: shape('rect', 0, 20, 170, 80, 'b', 'ice', 'Opens the link'), b: shape('rect', 270, 20, 170, 80, 'c', 'ice', 'Signs in'), c: shape('diamond', 530, -10, 190, 140, 'd', 'apricot', 'Has a project?'), d: shape('rect', 530, 220, 190, 80, 'e', 'mint', 'Starts a session', { fill: 'solid' }), e: shape('sticky', 0, 180, 170, 150, 'f', 'iris', 'Most people stop here on a phone'), f: shape('sticky', 220, 200, 170, 150, 'g', 'orchid', 'Ask for the name later'), ab: line('a', 'b', 'h'), bc: line('b', 'c', 'i'), cd: line('c', 'd', 'j') }})
/** The page behind an id: one of the person's own, or one that somebody shared. */
const insideOf = (world: World, id?: string): Pick<FakePage, 'title' | 'format' | 'latestVersion' | 'poster'> => {
  const mine = part(world, 'pages', pages).find((one) => one.id === id)
  if (mine) return mine
  const given = (part(world, 'sharedWithMe', withMe) as { pageId?: string; title: string; pageFormat?: string; poster?: string }[]).find((one) => one.pageId === id)
  if (!given) throw new Refused(404, 'not_found', 'This page is gone.')
  return part(world, `given:${id}`, () => ({ title: given.title, format: given.pageFormat ?? 'html', latestVersion: 2, poster: given.poster }))
}

export default {
  'GET /v1/artifacts': ({ world, query }) => {
    if (query.get('scope') !== 'shared_by_me') return partOf('artifacts', part(world, 'sharedWithMe', withMe), query)
    const of = query.get('session')
    const mine = part(world, 'sharedByMe', byMe)
    if (!of) return partOf('artifacts', mine, query)
    return { artifacts: mine.filter((a) => a.pageId === of || a.pageId === `pag_${of}` || `pag_${a.id}` === of) }
  },
  'GET /v1/pages/:id': ({ world, params }) => {
    const page = pageOf(world, params.id)
    return { ...page, versions: Array.from({ length: page.latestVersion }, (_, i) => ({ version: i + 1, title: i ? page.title : `${page.title} draft`, createdAt: ago(7 + 5 * (page.latestVersion - 1 - i)) })) }
  },
  'GET /v1/pages/:id/export': ({ world, params, query }) => {
    const page = pageOf(world, params.id)
    const format = query.get('format') ?? ''
    if (!['png', 'svg', 'pdf', 'pptx', 'html', 'zip'].includes(format)) throw new Refused(400, 'invalid_request', 'No such format.')
    const board = query.get('board')
    return new Bytes(Buffer.from(`${page.title} as ${format}`), 'application/octet-stream', { 'content-disposition': `attachment; filename="${[page.title, board].filter(Boolean).join(' ')}.${format}"`, ...(format === 'pdf' && page.format === 'board' && { 'x-nexus-export-failed': encodeURIComponent(JSON.stringify([{ board: 'Invite' }])) }) })
  },
  'POST /v1/pages/:id/boards/ask': ({ world, params, body }) => {
    const { ask, board } = body as { ask: string; board: string }
    pageOf(world, params.id)
    return { session: { id: emptyChat(world) }, instruction: `Make ${ask} of the board ${board}.` }
  },
  'POST /v1/artifacts/:id/remix': ({ world, params }) => {
    const from = part(world, 'sharedWithMe', withMe).find((a) => a.id === params.id)
    if (!from) throw new Refused(404, 'not_found', 'This page is gone.')
    part(world, 'pages', pages).push({ id: `pag_remix_${params.id}`, title: from.title, format: 'md', latestVersion: 1, updatedAt: ago(0) })
    return { page: { id: `pag_remix_${params.id}` }, session: { id: emptyChat(world) } }
  },
  'POST /v1/pages/:id/share': ({ world, params, body }) => {
    const page = pageOf(world, params.id)
    const { audience, role, people, teams, version, expiresIn, expiresAt } = body as { audience: string; role: string; people?: string[]; teams?: string[]; version?: number; expiresIn?: string; expiresAt?: string }
    const bad = (why: string) => new Refused(400, 'invalid_request', why)
    if (!['org', 'teams', 'people', 'external', 'public'].includes(audience)) throw bad('Choose who can open the page.')
    if (role !== 'view' && !(role === 'edit' && ['org', 'teams', 'people'].includes(audience))) throw bad('This audience cannot edit.')
    if (audience === 'teams' && !teams?.length) throw bad('Choose at least one team or person.')
    if ((audience === 'people' || audience === 'external') && !people?.length) throw bad('Choose at least one team or person.')
    if (version !== undefined && (role === 'edit' || version < 1 || version > page.latestVersion)) throw bad('No such version.')
    if (expiresIn !== undefined && (audience !== 'public' || !/^(1|7|30|90|365)d$/.test(expiresIn))) throw bad('No such expiry.')
    // The organization's settings, as `org.ts` keeps them; none yet means its defaults there, public page links off.
    const rules = (world.rest?.orgSettings ?? {}) as Record<string, unknown>
    const mode = rules['artifacts.external'] ?? 'public'
    const no = (why: string) => new Refused(403, 'forbidden', why)
    if (audience === 'external' && mode === 'off') throw no('Your organization has turned off sharing outside it.')
    if (audience === 'public' && (mode !== 'public' || rules['artifacts.pages.public'] !== true)) throw no('Your organization has turned off public links for pages.')
    const max = (rules['artifacts.external.expiry'] as { maxDays?: number } | undefined)?.maxDays ?? 30
    if (audience === 'public' && !expiresAt && !(expiresIn && Number(expiresIn.slice(0, -1)) <= max)) throw bad('A public link needs an expiry within your organization’s maximum.')
    const all = part(world, 'sharedByMe', byMe)
    const made = share(`art_new${all.length}`, page.title, 0, { pageId: page.id, mine: true, pageRole: role, pageVersion: version, audience: { kind: audience, people, teams }, publicUrl: `https://nexus.example/a/new${all.length}`, expiresAt: expiresAt ?? (expiresIn ? new Date(Date.now() + Number(expiresIn.slice(0, -1)) * 86_400_000).toISOString() : undefined) })
    all.push(made)
    return made
  },
  'GET /v1/pages/:id/versions/:version/source': ({ world, params }) => {
    const page = insideOf(world, params.id)
    if (params.version !== 'latest' && !(Number(params.version) >= 1 && Number(params.version) <= page.latestVersion)) throw new Refused(404, 'not_found', 'No such version.')
    return new Bytes(Buffer.from(textOf(world, params.id!, params.version === 'latest' ? page.latestVersion : Number(params.version))), 'text/plain; charset=utf-8')
  },
  'GET /v1/pages/:id/comments': ({ world, params }) => ({ comments: commentsOf(world, params.id), owner: true }),
  'POST /v1/pages/:id/comments': ({ world, params, body }) => {
    const { body: text, threadId, quote, prefix, suffix, pin, version } = body as { body: string; threadId?: string } & Partial<Comment>
    if (Object.keys(body as object).some((key) => !['body', 'threadId', 'quote', 'prefix', 'suffix', 'pin', 'version'].includes(key)) || (threadId && (quote || pin)) || (quote && pin)) throw new Refused(400, 'invalid_request', 'A comment is on a passage, on a pin, or in a thread.')
    const all = commentsOf(world, params.id)
    if (!text?.trim() || text.length > 4000) throw new Refused(400, 'invalid_request', 'A comment is 1 to 4000 characters.')
    if (threadId && !all.some((c) => c.id === threadId && !c.threadId)) throw new Refused(404, 'not_found', 'This thread is gone.')
    const made: Comment = { id: `cmt_${all.length + 1}`, threadId, quote, prefix, suffix, pin, version: version ?? 1, author: 'Sam Example', mine: true, body: text.trim(), createdAt: ago(0) }
    all.push(made)
    return made
  },
  'PATCH /v1/pages/:id/comments/:comment': ({ world, params, body }) => {
    const found = commentsOf(world, params.id).find((c) => c.id === params.comment && !c.threadId)
    const { resolved } = body as { resolved?: boolean }
    if (!found || typeof resolved !== 'boolean') throw new Refused(404, 'not_found', 'This thread is gone.')
    found.resolvedAt = resolved ? ago(0) : undefined
    return found
  },
  'DELETE /v1/pages/:id/comments/:comment': ({ world, params }) => {
    const all = commentsOf(world, params.id)
    if (!all.some((c) => c.id === params.comment)) throw new Refused(404, 'not_found', 'This comment is gone.')
    all.splice(0, all.length, ...all.filter((c) => c.id !== params.comment && c.threadId !== params.comment))
  },
  'GET /v1/pages/:id/versions/:version/poster': ({ world, params }) => {
    const { poster } = insideOf(world, params.id)
    if (!poster) throw new Refused(404, 'poster_unavailable', 'This page has no picture.')
    return new Bytes(readFileSync(new URL(`../posters/${poster}.webp`, import.meta.url)), 'image/webp')
  },
  'GET /v1/pages': ({ world, query }) => partOf('pages', part(world, 'pages', pages), query),
  'GET /v1/pages/:id/versions/:version/frame': ({ world, params }) => {
    const page = insideOf(world, params.id)
    const version = Number(params.version) || page.latestVersion
    const { versions, typed } = written(world, params.id!)
    if (params.version === 'live' || versions[version] !== undefined || canvasOf(textOf(world, params.id!, version))) return { title: page.title, pageId: params.id, version, ...frameOf(drawn((params.version === 'live' ? typed : undefined) ?? textOf(world, params.id!, version), page.format)) }
    return { ...frame(page.title, version, page.format), pageId: params.id, version }
  },
  'GET /v1/artifacts/:id/frame': ({ world, params }) => {
    const found = part(world, 'sharedWithMe', withMe).concat(unlisted(world)).find((a) => a.id === params.id)
    const { versions, typed } = found?.pageId ? written(world, found.pageId) : {}
    const text = typed ?? Object.values(versions ?? {}).at(-1) ?? (found?.pageId === 'pag_design' ? DESIGN_SOURCE : undefined)
    return found && text ? { title: found.title, pageId: found.pageId, ...frameOf(drawn(text, found.pageFormat ?? 'html')) } : { ...frame(found?.title ?? 'Page'), pageId: found?.pageId }
  },
  'GET /v1/artifacts/:id': ({ world, params }) => {
    const chat = chatShare(world, params.id)
    if (chat) return { ...chat, messages: [] }
    const known = [...unlisted(world), ...part(world, 'sharedWithMe', withMe), ...part(world, 'sharedByMe', byMe)].find((one) => one.id === params.id)
    if (known) return known
    if (!params.id?.endsWith('.md')) throw new Refused(404, 'not_found', 'Not found.')
    return '# Why sign-up is slow\n\n**You:** why does sign-up take 8 seconds?\n\n**Nexus:** the welcome email is sent before the reply. Send it after.\n\n```ts\nawait reply(res)\nvoid send(email)\n```'
  },
  'GET /v1/artifacts/:id/attachments/:attachment': () => new Bytes(readFileSync(new URL('../posters/survey.webp', import.meta.url)), 'image/webp'),
  'POST /v1/artifacts/:id/continue': ({ world, params }) => {
    const from = part(world, 'sharedWithMe', withMe).find((one) => one.id === params.id) as { allowContinue?: boolean } | undefined
    if (!from) throw new Refused(404, 'not_found', 'Not found.')
    if (!from.allowContinue) throw new Refused(403, 'continue_not_allowed', 'Its author does not let readers continue it.')
    return { id: emptyChat(world), org: { name: 'Acme', current: true }, orgCreated: false }
  },
  'DELETE /v1/artifacts/:id': ({ world, params }) => {
    endChatShare(world, params.id)
    for (const a of pageShares(world)) if (a.id === params.id) a.status = 'revoked'
  },
  'DELETE /v1/pages/:id': ({ world, params }) => {
    const all = part(world, 'pages', pages)
    all.splice(all.findIndex((p) => p.id === params.id), 1)
  },
} satisfies Routes
