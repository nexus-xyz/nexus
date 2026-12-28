// The notice Nexus posts for desktop users in the downloads bucket (nexus-desktop-updates/src/notice.rs). It reaches a
// build whose updates are stuck.

export const NOTICE_URL = 'https://downloads.nexus.inc/desktop/stable/notice.json'
export interface ServerNotice {
  text: string
  url?: string
  /** This version must be updated. */
  required: boolean
}

const parts = (version: string) => /^v?(\d+)\.(\d+)\.(\d+)(-[\w.]+)?$/.exec(version)
/** Whether `version` is `least` or later. A pre-release comes before its release. */
function atLeast(version: string, least: string) {
  const [a, b] = [parts(version), parts(least)]
  if (!a || !b) return false
  for (let i = 1; i <= 3; i++) if (Number(a[i]) !== Number(b[i])) return Number(a[i]) > Number(b[i])
  return !a[4] || a[4] === b[4]
}

/** What this build shows of the file. Null: nothing, which a broken file says too. */
export function serverNotice(body: string, installed: string, channel: string): ServerNotice | null {
  if (body.length > 16 * 1024) return null
  let value: unknown
  try {
    value = JSON.parse(body)
  } catch {
    return null
  }
  const { message, url, min_version: least, channels } = (value ?? {}) as { message?: unknown; url?: unknown; min_version?: unknown; channels?: unknown }
  const text = typeof message === 'string' ? message.trim() : ''
  // eslint-disable-next-line no-control-regex
  if (!text || [...text].length > 280 || /[\x00-\x1f\x7f]/.test(text)) return null
  if (url != null && !(typeof url === 'string' && /^https:\/\/([\w-]+\.)*nexus\.(inc|xyz)(\/|$)/.test(url))) return null
  if (channels != null) {
    if (!Array.isArray(channels) || !channels.every((one) => one === 'stable' || one === 'beta' || one === 'internal')) return null
    if (channels.length > 0 && !channels.includes(channel)) return null
  }
  const link = typeof url === 'string' ? url : undefined
  if (least == null) return { text, url: link, required: false }
  if (typeof least !== 'string' || !parts(least)) return null
  if (atLeast(installed, least)) return null
  return { text: `This version of Nexus (${installed}) must be updated to ${least.replace(/^v/, '')} or later. ${text}`, url: link, required: true }
}
