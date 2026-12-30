import { useEffect } from 'react'
import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import type { ChangeStatus, FileEntry, FileMatch, ReadSessionFileAnswer } from '@shared/nexus-kit/protocol/types'
import { queryClient } from '@/services/query'
import { bySession, kept } from '../kept'
import { scopedStore } from '../scope'
import { decode, encodeText } from './bytes'
import { limit, offers } from './server'
import { meant, warn, type Warned } from '@/lib/again'
import { type Draft, keepFileDraft, keptDrafts } from './unsaved'
import { CUT } from './place'
import { watchChanges } from './watch'
import { inSession } from '../change'

export type { Draft }

// A session's files, read and written on its computer.

/** The most entries the tree takes at first, and after "Show all". */
export const FIRST_FILES = 25_000
export const ALL_FILES = 250_000

/** Its server gives the person the folder, and it is a session with one: a chat has none. */
export const hasFiles = (place: string) => offers(place, 'workspace')

const key = (session: string, ...rest: unknown[]) => ['workbench', session, 'files', ...rest]

export interface FileList {
  entries: FileEntry[]
  /** The folder holds more than were read. */
  more: boolean
}

async function readList(session: string, most: number): Promise<FileList> {
  const entries: FileEntry[] = []
  let cursor: string | undefined
  do {
    const page = await inSession(session, 'listSessionFiles', { recursive: true, cursor })
    entries.push(...page.entries)
    cursor = page.next ?? undefined
  } while (cursor && cursor !== CUT && entries.length < most)
  return { entries: entries.slice(0, most), more: !!cursor || entries.length > most }
}

export function useFileList(session: string, all: boolean) {
  return useQuery({
    queryKey: key(session, 'list', all),
    queryFn: () => readList(session, all ? ALL_FILES : FIRST_FILES),
    staleTime: 2_000,
    // Nobody watches the folder while its list is not on screen: what came meanwhile is read, however short that was.
    refetchOnMount: 'always',
  })
}

/** What changed against the last commit, by path. The tree marks these files. */
export function useFileStatus(session: string) {
  return useQuery({
    queryKey: key(session, 'status'),
    queryFn: async () => {
      const status = new Map<string, ChangeStatus>()
      let cursor: string | undefined
      do {
        const page = await inSession(session, 'getSessionChanges', { against: { kind: 'head' }, cursor })
        for (const file of page.files) status.set(file.path, file.status)
        cursor = page.next ?? undefined
      } while (cursor && status.size < 5_000)
      return status
    },
    staleTime: 2_000,
    refetchOnMount: 'always',
    retry: false,
  })
}

/** Text that the editor opens and saves. */
export const TEXT_LIMIT = 1024 * 1024
const NOTEBOOK_LIMIT = 64 * 1024 * 1024
export const isNotebookPath = (path: string) => /\.ipynb$/i.test(path)
/** Pictures and PDFs for the preview. */
export const MEDIA_LIMIT = 16 * 1024 * 1024
export const VIDEO_LIMIT = 50 * 1024 * 1024
// Keep the preview within pdf.js buffer limits.
export const PDF_LIMIT = 2 * 1024 ** 3

export interface FileContent {
  bytes: Uint8Array
  /** The text, or undefined for a file that is not UTF-8 text. */
  text?: string
  sha256: string
  size: number
  mediaType?: string
  /** Only the start was read. */
  cut: boolean
}

const MEDIA = /\.(png|jpe?g|gif|webp|avif|bmp|ico|pdf)$/i
export const VIDEO = /\.(mp4|webm|mov)$/i
export const isPdfPath = (path: string) => /\.pdf$/i.test(path)

const READ_AHEAD = 8

function pageBytes(page: ReadSessionFileAnswer) {
  return page.encoding === 'base64' ? decode(page.content) : new TextEncoder().encode(page.content)
}

/** Replay ordered engine answers for the transport benchmark. */
export function assemble(frames: readonly string[]): Uint8Array {
  let bytes: Uint8Array | undefined
  let offset = 0
  for (const frame of frames) {
    const { result } = JSON.parse(frame) as { result: ReadSessionFileAnswer }
    bytes ??= new Uint8Array(result.size)
    const part = pageBytes(result)
    bytes.set(part, offset)
    offset += part.length
  }
  if (offset !== bytes?.length) throw new Error('Incomplete file')
  return bytes
}

type FileUse = 'peek' | 'open'

/** Read up to the preview limit. Start over if the file changes between ranges. */
export async function readFile(session: string, path: string, use: FileUse = 'peek', tries = 0): Promise<FileContent> {
  const pdf = isPdfPath(path)
  const first = await inSession(session, 'readSessionFile', { path, offset: 0 })
  const { size, sha256, mediaType } = first
  // Above the notebook limit only the beginning of its source is useful.
  const notebook = use === 'open' && isNotebookPath(path) && size <= NOTEBOOK_LIMIT
  const most = notebook ? NOTEBOOK_LIMIT : VIDEO.test(path) ? VIDEO_LIMIT : pdf ? PDF_LIMIT : MEDIA.test(path) ? MEDIA_LIMIT : TEXT_LIMIT
  if (pdf && size > PDF_LIMIT) {
    return { bytes: new Uint8Array(0), sha256, size, mediaType: mediaType ?? undefined, cut: true }
  }
  const part = pageBytes(first)
  const length = Math.min(size, most)
  let bytes = part.subarray(0, most)
  if (first.nextOffset != null && part.length < length) {
    if (!part.length) throw new Error('The file read returned no data.')
    bytes = new Uint8Array(length)
    bytes.set(part)
    let next = first.nextOffset
    let stopped = false
    const binary = first.encoding === 'base64'
    async function readRanges() {
      while (!stopped && next < length) {
        let offset = next
        // Text follows the engine's character boundaries. Binary workers claim disjoint ranges.
        const end = binary ? Math.min(offset + part.length, length) : length
        next = end
        while (!stopped && offset < end) {
          const page = await inSession(session, 'readSessionFile', binary
            ? { path, offset, length: end - offset }
            : { path, offset })
          if (page.sha256 !== sha256) {
            stopped = true
            return
          }
          const data = pageBytes(page)
          bytes.set(data.subarray(0, end - offset), offset)
          // Even a binary file can contain a short UTF-8 range.
          if (page.nextOffset == null) {
            if (offset + data.length < end) stopped = true
            return
          }
          if (page.nextOffset <= offset) throw new Error('The file read returned no data.')
          offset = page.nextOffset
        }
      }
    }
    const workers = binary ? Math.min(READ_AHEAD, Math.ceil((length - next) / part.length)) : 1
    try {
      await Promise.all(Array.from({ length: workers }, readRanges))
    } catch (error) {
      // Pending requests can finish, but no worker should claim another range.
      stopped = true
      throw error
    }
    if (stopped) {
      if (tries > 2) throw new Error('The file keeps changing. Try again in a moment.')
      return readFile(session, path, use, tries + 1)
    }
  }
  const cut = (isNotebookPath(path) || first.nextOffset != null) && size > most
  return { bytes, text: pdf ? undefined : asText(bytes, cut), sha256, size, mediaType: mediaType ?? undefined, cut }
}

function asText(bytes: Uint8Array, cut: boolean): string | undefined {
  if (bytes.subarray(0, 8_000).includes(0)) return undefined
  try {
    // A cut file may end inside a character.
    return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes, { stream: cut })
  } catch {
    return undefined
  }
}

const PREFETCH_FRESH_MS = 5_000

const fileQuery = (session: string, path: string, use: FileUse = 'peek') => ({
  // A notebook's source prefix and its full contents must never share a cache entry.
  queryKey: key(session, use === 'peek' && isNotebookPath(path) ? 'prefix' : 'file', path),
  queryFn: () => readFile(session, path, use),
  staleTime: isPdfPath(path) ? PREFETCH_FRESH_MS : 0,
  gcTime: isPdfPath(path) ? PREFETCH_FRESH_MS : 60_000,
  retry: false,
})

export const prefetchFile = (session: string, path: string) => queryClient.fetchQuery(fileQuery(session, path))
export const useFile = (session: string, path: string, use?: FileUse) => useQuery(fileQuery(session, path, use))

const BLOCK = 512 * 1024

export interface PdfHead extends FileContent {
  width: number
  block(offset: number): Promise<Uint8Array>
}

export class PdfChanged extends Error {
  readonly kind = 'changed'
}

export async function pdfHead(session: string, path: string): Promise<PdfHead> {
  const width = Math.min(BLOCK, limit(session, 'fileBytes', BLOCK))
  const get = (offset: number, length: number) => inSession(session, 'readSessionFile', { path, offset, length })
  const first = await get(0, width)
  const { size, sha256, mediaType } = first
  async function block(start: number, page?: ReadSessionFileAnswer) {
    const end = Math.min(size, start + width)
    const bytes = new Uint8Array(end - start)
    for (let offset = start; offset < end;) {
      const answer = page ?? await get(offset, end - offset)
      page = undefined
      if (answer.sha256 !== sha256 || answer.size !== size) throw new PdfChanged('The PDF changed on disk.')
      const part = pageBytes(answer)
      if (!part.length) throw new Error('The file read returned no data.')
      bytes.set(part.subarray(0, end - offset), offset - start)
      offset += part.length
      if (offset < end && answer.nextOffset !== offset) throw new PdfChanged('The PDF changed on disk.')
    }
    return bytes
  }
  const cut = size > PDF_LIMIT
  return { bytes: cut ? new Uint8Array() : await block(0, first), size, sha256, mediaType: mediaType ?? undefined, width, block, cut }
}

const pdfQuery = (session: string, path: string) => ({
  ...fileQuery(session, path),
  queryKey: key(session, 'file', path, 'pdf'),
  queryFn: () => pdfHead(session, path),
  structuralSharing: (old: unknown, value: unknown) => {
    const next = value as PdfHead
    const prior = old as PdfHead | undefined
    return prior?.sha256 === next.sha256 && prior.size === next.size ? prior : next
  },
})

export const prefetchPdfSource = (session: string, path: string) => queryClient.fetchQuery(pdfQuery(session, path))
export const usePdfSource = (session: string, path: string) => useQuery(pdfQuery(session, path))

export async function writeFile(session: string, path: string, text: string, baseSha256: string | null) {
  const most = Math.min(TEXT_LIMIT, limit(session, 'fileBytes', TEXT_LIMIT))
  const data = new TextEncoder().encode(text)
  if (data.length > most) throw new Error('This file is over the 1 MB editing limit. Open it in an editor on its machine to change it.')
  const answer = await inSession(session, 'writeSessionFile', { path, content: encodeText(text), encoding: 'base64', baseSha256 })
  queryClient.setQueryData<FileContent>(key(session, 'file', path), (had) => ({ mediaType: had?.mediaType, bytes: data, text, sha256: answer.sha256, size: answer.size, cut: false }))
  void queryClient.invalidateQueries({ queryKey: key(session, 'status') })
  return answer.sha256
}

/** Saves the draft, over what it started from or over `over`. What is typed while it saves stays unsaved. */
export async function saveDraft(session: string, path: string, over?: string) {
  const saved = filesView(session).drafts[path]
  if (!saved) return
  const sha256 = await writeFile(session, path, saved.text, over ?? saved.baseSha256)
  // Nothing may be awaited from here: the views draw next, with the new file and this draft.
  const now = filesView(session).drafts[path]
  if (now) setDraft(session, path, now.text === saved.text ? undefined : { text: now.text, base: saved.text, baseSha256: sha256 })
}

/** Lines that hold the words, in every file. */
export function useTextSearch(session: string, query: string) {
  return useInfiniteQuery({
    queryKey: key(session, 'search', query),
    queryFn: ({ pageParam }) => inSession(session, 'searchSessionFiles', { query, by: 'text', cursor: pageParam }),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page) => page.next ?? undefined,
    enabled: !!query,
    select: (data): { matches: FileMatch[]; more: boolean } => ({ matches: data.pages.flatMap((page) => page.matches), more: !!data.pages.at(-1)?.next }),
    staleTime: 2_000,
  })
}

export const reloadFiles = (session: string) => queryClient.invalidateQueries({ queryKey: key(session) })

/** Reads the list and the open file again when something in the folder changes. */
export function useFileWatch(session: string) {
  useEffect(() => (offers(session, 'fullWorkspace') ? watchChanges(session) : undefined), [session])
}

// What is open. The open files are kept on this device and come back after a restart; the rest lives with the window.

export interface OpenFile {
  path: string
  /** A pinned tab stays; the one that is not pinned is replaced by the next file looked at. */
  pinned: boolean
}

export interface FilesView {
  tabs: OpenFile[]
  path?: string
  /** A line to show, from a search result. */
  line?: number
  closed: string[]
  expanded: Record<string, boolean>
  query: string
  by: 'name' | 'text'
  all: boolean
  /** Markdown, HTML and pictures show as such, not as text. */
  preview: boolean
  drafts: Record<string, Draft | undefined>
  /** A tab whose close would drop unsaved words: close again, after a moment, to do it. */
  discard?: Warned
}

const fresh: FilesView = { tabs: [], closed: [], expanded: {}, query: '', by: 'name', all: false, preview: true, drafts: {} }
const MAX_TABS = 20

/** A file that was asked for by hand: its view takes the cursor once it is drawn, if that is soon. */
export const useCursor = scopedStore<{ path?: string; asked: number }>(() => ({ asked: -Infinity }))
// A person who types after asking keeps the cursor where they type.
const stopAsking = () => useCursor.setState({ asked: -Infinity })
export function focusFile(path: string) {
  globalThis.window?.addEventListener('input', stopAsking, { capture: true, once: true })
  useCursor.setState({ path, asked: performance.now() })
}

/** Gives `target` the focus when its file is asked for. Returns how to stop listening. */
export function takeFocus(path: string, target: { readonly current: { focus(options?: FocusOptions): void } | null }) {
  let later: ReturnType<typeof setTimeout> | undefined
  function look() {
    clearTimeout(later)
    const { path: wanted, asked } = useCursor.getState()
    if (wanted !== path || performance.now() - asked > 5_000) return
    // After the dialog that asked has given the focus back.
    later = setTimeout(() => {
      target.current?.focus({ preventScroll: true })
      stopAsking()
    }, 80)
  }
  look()
  const stop = useCursor.subscribe(look)
  return () => {
    stop()
    clearTimeout(later)
  }
}

export const useFilesViews = scopedStore<Record<string, FilesView>>(() => ({}))
export const useFilesView = (session: string): FilesView => useFilesViews((s) => s[session]) ?? fresh
export const filesView = (session: string): FilesView => useFilesViews.getState()[session] ?? fresh
const useKeptTabs = kept<Pick<FilesView, 'tabs' | 'path' | 'expanded' | 'preview'>>('files-open', { session: bySession })
/** A view that this window has not touched starts from the files that were open. */
const start = (session: string): FilesView => ({ ...fresh, ...useKeptTabs.getState()[session] })

export function setFilesView(session: string, change: (view: FilesView) => Partial<FilesView>) {
  const view = useFilesViews.getState()[session] ?? start(session)
  const next = { ...view, ...change(view) }
  useFilesViews.setState({ [session]: next })
  const lasts = ['tabs', 'path', 'expanded', 'preview'] as const
  if (lasts.some((part) => next[part] !== view[part])) useKeptTabs.put(session, { tabs: next.tabs, path: next.path, expanded: next.expanded, preview: next.preview })
}

export function openFile(session: string, path: string, { pin = false, line }: { pin?: boolean; line?: number } = {}) {
  setFilesView(session, (view) => {
    let tabs = view.tabs.some((tab) => tab.path === path)
      ? view.tabs.map((tab) => (tab.path === path && pin ? { ...tab, pinned: true } : tab))
      : [...view.tabs.filter((tab) => tab.pinned || view.drafts[tab.path]), { path, pinned: pin }]
    while (tabs.length > MAX_TABS) {
      const oldest = tabs.find((tab) => tab.path !== path && !view.drafts[tab.path])
      if (!oldest) break
      tabs = tabs.filter((tab) => tab !== oldest)
    }
    return { tabs, path, line, discard: undefined, closed: view.closed.filter((one) => one !== path) }
  })
}

export function closeFile(session: string, path: string) {
  const { drafts, discard } = filesView(session)
  if (drafts[path]) {
    // The first close warns. One that was on its way, such as the second click of a double click, changes nothing.
    if (discard?.what !== path) return setFilesView(session, () => ({ discard: warn(path), path }))
    if (!meant(discard, path)) return
    // The second close drops the words for good.
    keepFileDraft(session, path, undefined)
  }
  setFilesView(session, (view) => {
    const at = view.tabs.findIndex((tab) => tab.path === path)
    const tabs = view.tabs.filter((tab) => tab.path !== path)
    return {
      tabs,
      discard: undefined,
      drafts: { ...view.drafts, [path]: undefined },
      path: view.path === path ? tabs[Math.min(at, tabs.length - 1)]?.path : view.path,
      closed: [path, ...view.closed.filter((one) => one !== path)].slice(0, MAX_TABS),
    }
  })
}

export function setDraft(session: string, path: string, draft: Draft | undefined) {
  keepFileDraft(session, path, draft)
  setFilesView(session, (view) => ({
    drafts: { ...view.drafts, [path]: draft },
    // Words typed after a warning are not the ones it warned about: a close warns again.
    discard: view.discard?.what === path ? undefined : view.discard,
    // What is being edited stays open.
    tabs: draft ? view.tabs.map((tab) => (tab.path === path ? { ...tab, pinned: true } : tab)) : view.tabs,
  }))
}


/** Brings back the words kept on this device that this window does not hold: after a reload, a crash or a quit. */
export function recallDrafts(session: string) {
  if (!useFilesViews.getState()[session] && useKeptTabs.getState()[session]) useFilesViews.setState({ [session]: start(session) })
  const had = filesView(session).drafts
  const back = Object.entries(keptDrafts(session)).filter(([path]) => !had[path])
  if (!back.length) return
  setFilesView(session, (view) => ({
    drafts: { ...view.drafts, ...Object.fromEntries(back) },
    tabs: [...view.tabs.filter((tab) => !back.some(([path]) => path === tab.path)), ...back.map(([path]) => ({ path, pinned: true }))],
    path: view.path ?? back[0]![0],
  }))
}

/** The files with unsaved words that this window holds. */
export const unsavedCount = (views: Record<string, FilesView> = useFilesViews.getState()) =>
  Object.values(views).reduce((sum, view) => sum + Object.values(view.drafts).filter(Boolean).length, 0)


/**
 * The file an answer means by `path`. An agent often names a file by its end (`login.ts`): the one file whose path
 * ends so. Else the path as written, and Files says when there is none.
 */
export async function findFile(session: string, path: string): Promise<string> {
  if (path.startsWith('/') || path.startsWith('~')) return path
  const list = await queryClient.fetchQuery({ queryKey: key(session, 'list', false), queryFn: () => readList(session, FIRST_FILES), staleTime: 2_000 }).catch(() => undefined)
  const files = (list?.entries ?? []).filter((entry) => entry.kind === 'file')
  if (files.some((entry) => entry.path === path)) return path
  const ending = files.filter((entry) => entry.path.endsWith(`/${path}`))
  return ending.length === 1 ? ending[0]!.path : path
}
