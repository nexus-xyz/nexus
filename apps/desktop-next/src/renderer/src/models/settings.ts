import type { Theme } from '@shared/contract'
import { DEFAULT_REPLY_STREAMING, parseReplyStreaming, type ReplyStreaming } from '@shared/view-models'
import { call, platform } from '@/services/platform'
import { debouncedWriter, readJson } from '@/services/persist'
import { deviceStore } from './scope'

// How this device shows the app. Settings that follow the person come from Gateway and are queries, not this.

export const ZOOM = { min: 0.5, max: 2, step: 0.1 }
/** The rail: a button of 36 px, and as much ground on both sides of it. */
export const RAIL = 52
/** The rail and the list. */
export const SIDEBAR = { min: 264, max: 420, usual: 300 }
export const PANE = { min: 360, max: 900, usual: 440 }

export interface Settings {
  theme: Theme
  /** How see-through the window is and how much it blurs, 0 to 100 each (./glass.ts). */
  seeThrough: number
  blur: number
  zoom: number
  sidebar: boolean
  sidebarWidth: number
  paneWidth: number
  /** Whether an answer shows by paragraph, whole or word by word. */
  replies: ReplyStreaming
  /** The side pane goes to the files the agent edits. */
  followEdits: boolean
  /** The team at the foot of the sidebar, and whether it is unfolded. */
  team: boolean
  teamOpen: boolean
  /** The first-run steps put off for later: the sidebar's "Finish setup". */
  setupLeft: string[]
  /** `wide` grows with the window, `fit` takes all of it, `custom` as the two sizes below say. */
  width: 'standard' | 'wide' | 'fit' | 'custom'
  /** Custom: the share of the window's room, and the most characters in a line. */
  widthShare: number
  widthChars: number
  /** Less motion, whatever the system says. */
  reduceMotion: boolean
  /** While scrolled up, the message being answered stays at the top. */
  pinPrompt: boolean
  /** Artifacts as a gallery, not as a list. */
  gallery: boolean
  /** A soft sound when the person sends and when an answer is there (./cue.ts). */
  sounds: boolean
  agentLogos: boolean
  /** The IDE's editor takes vim's keys. */
  vim: boolean
}

const SHARE = { min: 0, max: 100 }
export const WIDTH_SHARE = { min: 50, max: 100, step: 5, usual: 80 }
export const WIDTH_CHARS = { min: 88, max: 240, step: 4, usual: 140 }

const between = ({ min, max }: { min: number; max: number }, value: number) => Math.min(max, Math.max(min, value))
const number = (value: unknown, usual: number) => (typeof value === 'number' && Number.isFinite(value) ? value : usual)

function read(): Settings {
  const saved = readJson<Partial<Settings>>('settings', {}, (v): v is Partial<Settings> => typeof v === 'object' && v !== null)
  return {
    theme: saved.theme === 'light' || saved.theme === 'dark' ? saved.theme : 'system',
    seeThrough: between(SHARE, number(saved.seeThrough, 40)),
    blur: between(SHARE, number(saved.blur, 50)),
    zoom: between(ZOOM, number(saved.zoom, 1)),
    sidebar: saved.sidebar !== false,
    sidebarWidth: between(SIDEBAR, number(saved.sidebarWidth, SIDEBAR.usual)),
    paneWidth: between(PANE, number(saved.paneWidth, PANE.usual)),
    replies: parseReplyStreaming(saved.replies ?? '') ?? DEFAULT_REPLY_STREAMING,
    followEdits: saved.followEdits !== false,
    team: saved.team === true,
    teamOpen: saved.teamOpen === true,
    width: saved.width === 'wide' || saved.width === 'fit' || saved.width === 'custom' ? saved.width : 'standard',
    widthShare: between(WIDTH_SHARE, number(saved.widthShare, WIDTH_SHARE.usual)),
    widthChars: between(WIDTH_CHARS, number(saved.widthChars, WIDTH_CHARS.usual)),
    reduceMotion: saved.reduceMotion === true,
    pinPrompt: saved.pinPrompt === true,
    gallery: saved.gallery !== false,
    sounds: saved.sounds !== false,
    agentLogos: saved.agentLogos !== false,
    vim: saved.vim === true,
    setupLeft: Array.isArray(saved.setupLeft) ? saved.setupLeft.filter((step) => typeof step === 'string') : [],
  }
}

export const useSettings = deviceStore<Settings>(read)
useSettings.subscribe(debouncedWriter('settings'))

export const setTheme = (theme: Theme) => useSettings.setState({ theme })
export const setZoom = (zoom: number) => useSettings.setState({ zoom: between(ZOOM, Math.round(zoom * 10) / 10) })
export const zoomBy = (steps: number) => setZoom(useSettings.getState().zoom + steps * ZOOM.step)

// A window too small for both, by its size or by the zoom: the sidebar folds. A press opens it for now, and what the
// person chose for a larger window stays as it was.
const tiny = typeof matchMedia === 'function' ? matchMedia('(max-width: 679px)') : undefined
const useFold = deviceStore(() => ({ tiny: tiny?.matches ?? false, open: false }))
tiny?.addEventListener('change', ({ matches }) => useFold.setState({ tiny: matches, open: false }))

/** A phone: a small window that is pressed with a finger. The `phone` variant of ui/tokens.css says the same. */
const phone = typeof matchMedia === 'function' ? matchMedia('(max-width: 679px) and (pointer: coarse)') : undefined
const usePhoneNow = deviceStore(() => ({ is: phone?.matches ?? false }))
phone?.addEventListener('change', ({ matches }) => usePhoneNow.setState({ is: matches }))
export const usePhone = () => usePhoneNow((s) => s.is)
export const isPhone = () => usePhoneNow.getState().is
export const onPhone = (hears: () => void) => usePhoneNow.subscribe(hears)

export function useSidebarShown(): boolean {
  const chosen = useSettings((s) => s.sidebar)
  const fold = useFold()
  return fold.tiny ? fold.open : chosen
}
/** The window is too small for the sidebar beside the page: opened there, it lies over it. */
export const useSidebarOver = () => useFold((s) => s.tiny)
export const foldSidebar = () => useFold.setState({ open: false })
export const sidebarShown = () => (useFold.getState().tiny ? useFold.getState().open : useSettings.getState().sidebar)
/** The rail is there: beside the page always, and over it with the sidebar. */
export const railShown = () => !useFold.getState().tiny || useFold.getState().open
export const toggleSidebar = () => (useFold.getState().tiny ? useFold.setState((s) => ({ open: !s.open })) : useSettings.setState((s) => ({ sidebar: !s.sidebar })))
export const setSidebarWidth = (width: number) => useSettings.setState({ sidebarWidth: between(SIDEBAR, Math.round(width)) })
export const setPaneWidth = (width: number) => useSettings.setState({ paneWidth: between(PANE, Math.round(width)) })
export const setFollowEdits = (followEdits: boolean) => useSettings.setState({ followEdits })
export const setTeam = (team: boolean) => useSettings.setState({ team })
export const setTeamOpen = (teamOpen: boolean) => useSettings.setState({ teamOpen })
export const setSetupLeft = (setupLeft: string[]) => useSettings.setState({ setupLeft })
export const setWidth = (width: Settings['width']) => useSettings.setState({ width })
export const setWidthShare = (widthShare: number) => useSettings.setState({ widthShare: between(WIDTH_SHARE, widthShare) })
export const setWidthChars = (widthChars: number) => useSettings.setState({ widthChars: between(WIDTH_CHARS, widthChars) })

/** A character's width and the gutters beside the column (nexus-desktop-values/src/chat_width.rs). */
const CHAR = 7.7
const GUTTERS = 48
/** The column of a custom width in `room` pixels. */
export const customColumn = (room: number, share: number, chars: number) => Math.round(Math.min(Math.max(88 * CHAR + GUTTERS, (room * share) / 100), chars * CHAR + GUTTERS, room) - GUTTERS)
export const charsIn = (column: number) => Math.round(column / CHAR)
export const setReduceMotion = (reduceMotion: boolean) => useSettings.setState({ reduceMotion })
export const setPinPrompt = (pinPrompt: boolean) => useSettings.setState({ pinPrompt })
export const setGallery = (gallery: boolean) => useSettings.setState({ gallery })
export const setSounds = (sounds: boolean) => useSettings.setState({ sounds })
export const setVim = (vim: boolean) => useSettings.setState({ vim })
export const setReplies = (replies: ReplyStreaming) => useSettings.setState({ replies })

/** Puts the theme, the zoom, the width and the motion on this window, now and on every change. */
export function applySettings() {
  const apply = (now: Settings, was?: Settings) => {
    if (now.theme !== was?.theme) {
      if (now.theme === 'system') delete document.documentElement.dataset.theme
      else document.documentElement.dataset.theme = now.theme
      void call('app.setTheme', { theme: now.theme })
    }
    if (now.zoom !== was?.zoom) platform().setZoom(now.zoom)
    if (now.width !== was?.width) document.documentElement.dataset.width = now.width
    if (now.widthShare !== was?.widthShare) document.documentElement.style.setProperty('--lane-share', `${now.widthShare}%`)
    if (now.widthChars !== was?.widthChars) document.documentElement.style.setProperty('--lane-most', `${now.widthChars * CHAR + GUTTERS}px`)
    if (now.agentLogos !== was?.agentLogos) document.documentElement.toggleAttribute('data-hide-agent-logos', !now.agentLogos)
    if (now.reduceMotion !== was?.reduceMotion) document.documentElement.toggleAttribute('data-reduce-motion', now.reduceMotion)
  }
  apply(useSettings.getState())
  // The app that this one took the place of, once.
  void call('app.takeEarlierLook').then((look) => look && useSettings.setState(look), () => {})
  useSettings.subscribe(apply)
  // Another window changed them. Its sidebar and widths stay its own.
  window.addEventListener('storage', ({ key }) => {
    if (key !== 'nexus.settings') return
    const saved = read()
    const now = useSettings.getState()
    const shared = ['theme', 'seeThrough', 'blur', 'zoom', 'replies', 'followEdits', 'width', 'widthShare', 'widthChars', 'reduceMotion', 'pinPrompt', 'agentLogos', 'sounds', 'vim', 'team', 'setupLeft'] as const
    if (shared.some((key) => saved[key] !== now[key])) useSettings.setState(Object.fromEntries(shared.map((key) => [key, saved[key]])))
  })
}
