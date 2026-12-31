import { app } from 'electron'
import { fetchOutside } from './artifactNet'
import { NOTICE_URL, serverNotice, type ServerNotice } from '@shared/serverNotice'
import { prefs } from './prefs'

let shown: ServerNotice | null = null

/** A missing or broken file clears it, and a network failure keeps what was shown. A build from source asks nothing. */
export async function readServerNotice(): Promise<ServerNotice | null> {
  const url = process.env.NEXUS_NOTICE_URL ?? (app.isPackaged ? NOTICE_URL : null)
  if (!url) return null
  try {
    const response = await fetchOutside(url, { cache: 'no-store' })
    const notice = response.ok ? serverNotice(await response.text(), app.getVersion(), prefs().updates.channel) : response.status === 404 ? null : shown
    // The least version in it is one of today's app, which counts apart from this one.
    shown = notice?.required ? null : notice
  } catch {}
  return shown
}
