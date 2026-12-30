import type { LatexSpot, LatexState, LatexTrouble } from '@shared/contract'
import { call, on, platform } from '@/services/platform'
import { onScopeReset, scopedStore, samePerson } from './scope'

export const isLatex = (path: string): boolean => /\.(tex|ltx)$/i.test(path)

interface Preview {
  open: boolean
  path?: string
  view?: string
  state?: LatexState
  statePath?: string
  trouble?: LatexTrouble
  mains?: string[]
  source?: boolean
  errors?: boolean
  listChoice?: boolean
  listOpen?: boolean
  sent?: string
  hiddenSince?: number
  request?: object
}

const closed: Preview = { open: false }
onScopeReset(() => {
  for (const old of Object.values(previews.getState())) release(old.view)
  for (const timer of releaseTimers.values()) clearTimeout(timer)
  releaseTimers.clear()
  stop?.()
})

const releaseTimers = new Map<string, ReturnType<typeof setTimeout>>()
const previews = scopedStore<Record<string, Preview>>(() => ({}))
export const useLatex = (place: string) => previews((all) => all[place] ?? closed)
export const previewOf = (place: string) => previews.getState()[place] ?? closed
export const latexState = (place: string) => previewOf(place).state
function put(place: string, change: Partial<Preview>) {
  const old = previewOf(place)
  const next = { ...old, ...change }
  const changed = next.state?.doc !== old.state?.doc
  if (changed) next.listChoice = undefined
  // A run can clear the rows while it works. Only its result ends an error streak.
  if (changed || change.state?.phase === 'idle') {
    const errors = !!next.state?.problems.some((p) => p.severity === 'error')
    if (changed || errors !== old.errors) {
      next.errors = errors
      next.sent = undefined
    }
  }
  next.listOpen = next.listChoice ?? (!!next.errors && !next.state?.pdf)
  clearTimeout(releaseTimers.get(place))
  releaseTimers.delete(place)
  if (next.hiddenSince !== undefined && next.view && !next.request && next.state?.phase === 'idle') {
    const remaining = next.hiddenSince + 5000 - Date.now()
    if (remaining > 0) {
      releaseTimers.set(place, setTimeout(() => put(place, {}), remaining))
    } else {
      release(next.view)
      next.view = undefined
    }
  }
  previews.setState({ [place]: next })
  if (old.view !== next.view) updateRenewal()
}

export const showProblems = (place: string, listChoice: boolean) => put(place, { listChoice })
export function markFix(place: string, state: LatexState, sent?: string) {
  if (previewOf(place).state === state) put(place, { sent })
}

export const showSource = (place: string, source: boolean) => put(place, { source })

const release = (view?: string) => {
  if (view) void call('latex.close', { view }).catch(() => {})
}

let stop: (() => void) | undefined
function listen() {
  if (stop) return
  const updates = on('latex.state', (state) => {
    for (const [place, old] of Object.entries(previews.getState())) {
      if (old.view && old.state?.doc === state.doc && old.state.run <= state.run) put(place, { state, trouble: undefined })
    }
  })
  // The bridge also calls the listener synchronously for an existing connection.
  const connected = platform().onConnected(() => {
    if (!stop) return
    for (const [place, old] of Object.entries(previews.getState())) {
      if (old.open && old.path && (old.hiddenSince === undefined || old.view || old.request)) void open(place, old.path, !!old.state && old.state.phase !== 'idle', undefined, true)
    }
  })
  const leave = () => Object.keys(previews.getState()).forEach(closePreview)
  window.addEventListener('pagehide', leave)
  stop = () => {
    connected()
    updates()
    clearInterval(renewal)
    renewal = undefined
    window.removeEventListener('pagehide', leave)
    stop = undefined
  }
}

let renewal: ReturnType<typeof setInterval> | undefined
function updateRenewal() {
  if (Object.values(previews.getState()).some((preview) => preview.view)) {
    renewal ??= setInterval(renew, 60_000)
  } else {
    clearInterval(renewal)
    renewal = undefined
  }
}

async function renew() {
  const views = Object.values(previews.getState()).flatMap(({ view }) => view ? [view] : [])
  if (!views.length) return
  const missing = await call('latex.keep', { views }).catch((): string[] => [])
  for (const [place, old] of Object.entries(previews.getState())) {
    if (old.path && old.view && missing.includes(old.view) && !old.request) void open(place, old.path, false)
  }
}

export function closePreview(place: string) {
  clearTimeout(releaseTimers.get(place))
  releaseTimers.delete(place)
  release(previewOf(place).view)
  const rest = { ...previews.getState() }
  delete rest[place]
  previews.setState(rest, true)
  if (Object.keys(rest).length) updateRenewal()
  else stop?.()
}

async function open(place: string, path: string, force: boolean, main?: string, reconnect = false) {
  listen()
  const old = previewOf(place)
  const request = {}
  put(place, { open: true, path, request, trouble: undefined, view: reconnect ? undefined : old.view, mains: path === old.path ? old.mains : undefined })
  try {
    const result = await call('latex.open', { place, path, main })
    if (previewOf(place).request !== request) return release(result.view)
    // Keep the previous lease until the replacement exists, even between chapters.
    if (!reconnect && old.view !== result.view) release(old.view)
    if (result.view === undefined) {
      put(place, { ...result, view: undefined, request: undefined, state: undefined, statePath: undefined })
      return
    }
    put(place, { ...result, statePath: path, request: undefined, trouble: undefined })
    if (force && result.state.phase === 'idle') await run(place, result.state.doc)
  } catch {
    const current = previewOf(place)
    if (current.request !== request) return
    if (current.statePath === path) {
      put(place, { request: undefined, trouble: 'crashed' })
    } else {
      release(current.view)
      put(place, { request: undefined, trouble: 'crashed', view: undefined, state: undefined, statePath: undefined })
    }
  }
}

async function run(place: string, doc: string) {
  try {
    await call('latex.compile', { doc })
  } catch {
    if (previewOf(place).state?.doc === doc) put(place, { trouble: 'crashed' })
  }
}

export async function compile(place: string, path: string, save?: () => Promise<boolean>): Promise<void> {
  const same = samePerson()
  if (!isLatex(path) || (save && !(await save())) || !same()) return
  const old = previewOf(place)
  showSource(place, false)
  if (old.view && old.path === path && old.state && !old.trouble && !old.request) return run(place, old.state.doc)
  await open(place, path, true)
}

export function leaveFiles(place: string) {
  if (previewOf(place).open) put(place, { hiddenSince: Date.now() })
}

export function followFile(place: string, path: string) {
  const old = previewOf(place)
  if (!old.open) return
  if (old.hiddenSince !== undefined || (!isLatex(path) && !old.source)) {
    put(place, { hiddenSince: undefined, source: isLatex(path) ? old.source : true })
  }
  if (old.path !== path && isLatex(path)) void open(place, path, false)
  else if (!old.view && old.state && old.path && !old.request) void open(place, old.path, false)
}

export const chooseMain = (place: string, path: string, main: string) => open(place, path, false, main)
export const cancelCompile = (doc: string) => call('latex.cancel', { doc })
const jumps = scopedStore<{ jump?: { doc: string; spot: LatexSpot; at: number } }>(() => ({}))
export const useLatexJump = () => jumps((s) => s.jump)
export function jumpInPdf(doc: string, spot: LatexSpot): void {
  for (const [place, old] of Object.entries(previews.getState())) if (old.state?.doc === doc) showSource(place, false)
  jumps.setState({ jump: { doc, spot, at: performance.now() } })
}
