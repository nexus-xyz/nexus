import type { ThreadStatus } from './types'

export function age(ms: number | undefined, now = Date.now()): string {
  if (!ms) return ''
  const s = Math.max(0, Math.round((now - ms) / 1000))
  if (s < 60) return 'now'
  const m = Math.round(s / 60)
  if (m < 60) return `${m}m`
  const h = Math.round(m / 60)
  if (h < 24) return `${h}h`
  const d = Math.round(h / 24)
  if (d < 7) return `${d}d`
  return `${Math.round(d / 7)}w`
}

export function duration(ms: number | undefined): string {
  if (!ms) return ''
  const s = Math.round(ms / 1000)
  if (s < 60) return `${s} s`
  const m = Math.floor(s / 60)
  return `${m} min ${s % 60} s`
}

export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000))
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}

export const isBusy = (s: ThreadStatus | undefined) => s === 'starting' || s === 'running' || s === 'approval'

export function statusWord(s: ThreadStatus | undefined): string | null {
  if (s === 'running' || s === 'starting') return 'Working'
  if (s === 'approval') return 'Needs you'
  return null
}

export function initials(name: string | null | undefined): string {
  const parts = (name ?? '').trim().split(/\s+/).filter(Boolean)
  return ((parts[0]?.[0] ?? '') + (parts[1]?.[0] ?? '')).toUpperCase() || '·'
}

/** "Opus 4.1" from a model id, when the host gave no name. */
export function modelLabel(id: string | null | undefined, names: Map<string, string>): string {
  if (!id) return 'Default'
  return names.get(id) ?? id.replace(/^claude-/, '').replace(/-/g, ' ')
}

export const isMac = () => window.nexus?.platform === 'darwin'
export const modKey = () => (isMac() ? '⌘' : 'Ctrl')
