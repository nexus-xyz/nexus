import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { configDir } from './paths'

// GPUI's settings.json (crates/nexus-desktop-services/src/settings.rs). We read it so Electron points at the same
// Gateway and organization; we only write the keys we own under `electron`.

export type DesktopSettings = { gatewayUrl?: string; uiUrl?: string; org?: string; keepAgentsRunning?: boolean; [k: string]: unknown }

export function readSettings(): DesktopSettings {
  try {
    return JSON.parse(readFileSync(join(configDir(), 'settings.json'), 'utf8')) as DesktopSettings
  } catch {
    return {}
  }
}

const LEGACY: Record<string, string> = { 'https://api.nexus.xyz': 'https://api.nexus.inc' }

export function gatewayUrl(settings = readSettings()): string {
  const raw = (settings.gatewayUrl as string | undefined) || process.env.NEXUS_URL || 'https://api.nexus.inc'
  const trimmed = raw.replace(/\/+$/, '')
  return LEGACY[trimmed] ?? trimmed
}

export function uiUrl(settings = readSettings()): string {
  return ((settings.uiUrl as string | undefined) || process.env.NEXUS_UI_URL || `${gatewayUrl(settings)}/app`).replace(/\/+$/, '')
}
