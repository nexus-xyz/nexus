import { create } from 'zustand'
import { applyDelta } from '@/lib/delta'
import type { AgentInfo, AuthState, CloudSession, Delta, LocalView, Project, Source, StoredEvent, ThreadSummary } from '@/lib/types'
import { threadKey } from '@/lib/types'
import type { Draft } from '@/lib/timeline'

// One store for the window: the account, the local service, projects and sessions, and the open sessions'
// events. Pushes from the host process land here; views read slices with selectors.

export type Route = { kind: 'home' } | { kind: 'thread'; source: Source; id: string }

export interface ThreadData {
  events: StoredEvent[]
  maxSeq: number
  drafts: Record<string, Draft>
  loading: boolean
  error: string | null
}

export type Theme = 'system' | 'light' | 'dark'

interface State {
  auth: AuthState
  device: { userCode: string; url: string } | null
  local: LocalView
  localOnly: boolean
  projects: Project[]
  threads: Record<string, ThreadSummary & { source: Source }>
  cloud: CloudSession[]
  cloudLinks: Record<string, string>
  agents: AgentInfo[]
  route: Route
  history: Route[]
  future: Route[]
  sidebar: boolean
  sidebarWidth: number
  theme: Theme
  zoom: number
  data: Record<string, ThreadData>
  pendingCloud: string | null
  /** The project the home composer starts in, picked from a project's + button. */
  newProject: string | null
}

const prefs = (() => {
  try {
    return JSON.parse(localStorage.getItem('nexus.prefs') ?? '{}') as Partial<Pick<State, 'sidebar' | 'sidebarWidth' | 'theme' | 'zoom'>>
  } catch {
    return {}
  }
})()

/** The last project list, drawn at once on open. The service's overview replaces it when it lands. */
const cachedProjects = (() => {
  try {
    return JSON.parse(localStorage.getItem('nexus.projects') ?? '[]') as Project[]
  } catch {
    return []
  }
})()

export const useApp = create<State>(() => ({
  auth: { status: 'checking' },
  device: null,
  local: { state: 'starting', error: null, host: null },
  localOnly: false,
  projects: cachedProjects,
  threads: {},
  cloud: [],
  cloudLinks: {},
  agents: [],
  route: { kind: 'home' },
  history: [],
  future: [],
  sidebar: prefs.sidebar ?? true,
  sidebarWidth: prefs.sidebarWidth ?? 256,
  theme: prefs.theme ?? 'system',
  zoom: prefs.zoom ?? 1,
  data: {},
  pendingCloud: null,
  newProject: null,
}))

useApp.subscribe((s, prev) => {
  if (s.projects !== prev.projects) {
    try {
      localStorage.setItem('nexus.projects', JSON.stringify(s.projects))
    } catch {}
  }
  if (s.sidebar === prev.sidebar && s.sidebarWidth === prev.sidebarWidth && s.theme === prev.theme && s.zoom === prev.zoom) return
  try {
    localStorage.setItem('nexus.prefs', JSON.stringify({ sidebar: s.sidebar, sidebarWidth: s.sidebarWidth, theme: s.theme, zoom: s.zoom }))
  } catch {}
})

const set = useApp.setState
const get = useApp.getState

export function navigate(route: Route) {
  const s = get()
  if (JSON.stringify(s.route) === JSON.stringify(route)) return
  set({ route, history: [...s.history, s.route].slice(-50), future: [] })
}
export function back() {
  const s = get()
  const prev = s.history[s.history.length - 1]
  if (prev) set({ route: prev, history: s.history.slice(0, -1), future: [s.route, ...s.future] })
}
export function forward() {
  const s = get()
  const next = s.future[0]
  if (next) set({ route: next, future: s.future.slice(1), history: [...s.history, s.route] })
}

export function upsertThreads(source: Source, list: ThreadSummary[], replace = false) {
  set((s) => {
    const threads = replace ? Object.fromEntries(Object.entries(s.threads).filter(([, t]) => t.source !== source)) : { ...s.threads }
    for (const t of list) threads[threadKey(source, t.id)] = { ...t, source }
    return { threads }
  })
}

function patchData(key: string, fn: (d: ThreadData) => ThreadData) {
  set((s) => {
    const d = s.data[key]
    if (!d) return s
    return { data: { ...s.data, [key]: fn(d) } }
  })
}

export function startLoading(key: string) {
  set((s) => ({ data: { ...s.data, [key]: s.data[key] ? { ...s.data[key]!, loading: true, error: null } : { events: [], maxSeq: 0, drafts: {}, loading: true, error: null } } }))
}

export function failLoading(key: string, error: string) {
  patchData(key, (d) => ({ ...d, loading: false, error }))
}

/**
 * Adds events in seq order and drops ones the window already has (section 7 catch-up rule). A live push can land
 * before the first page does, so older events still merge in by seq.
 */
export function addEvents(key: string, events: StoredEvent[], done = true) {
  patchData(key, (d) => {
    const have = new Set(d.events.map((e) => e.seq))
    const fresh = events.filter((e) => !have.has(e.seq))
    if (!fresh.length) return done ? { ...d, loading: false } : d
    const merged = [...d.events, ...fresh].sort((a, b) => a.seq - b.seq)
    const drafts = { ...d.drafts }
    for (const e of fresh) {
      const id = (e.event as { id?: string }).id
      if (id && (e.event.kind === 'text' || e.event.kind === 'thinking')) delete drafts[id]
      if (e.event.kind === 'turnEnd') for (const k of Object.keys(drafts)) delete drafts[k]
    }
    return { ...d, events: merged, maxSeq: merged[merged.length - 1]!.seq, drafts, loading: done ? false : d.loading }
  })
}

export function addDelta(key: string, delta: Delta) {
  patchData(key, (d) => {
    const next = applyDelta(d.drafts[delta.id]?.text, delta)
    const drafts = { ...d.drafts }
    if (next === null) delete drafts[delta.id]
    else drafts[delta.id] = { id: delta.id, text: next, parent: delta.parent }
    return { ...d, drafts }
  })
}

export const setState = set
export const getState = get
