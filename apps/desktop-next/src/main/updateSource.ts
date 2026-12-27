import { execFile } from 'node:child_process'
import { join } from 'node:path'

// Where a build takes its updates from, and on Windows whether a download is really ours.

export type Channel = 'stable' | 'beta'
export interface Source {
  /** `<feed>/<channel>/latest*.yml`. */
  feed: string
  channels: Channel[]
  /** Windows: the name in our certificate. */
  publisher?: string
}

/**
 * What a release writes into its own package.json (electron-builder.release.cjs), inside the part of the app that is
 * checked at each start. Null: a build that nobody released. It has no updates, and neither has one for Windows that
 * does not know whose signature to ask for.
 */
export function sourceOf(pack: unknown, platform = process.platform): Source | null {
  const { feed, channels, publisher } = ((pack as { nexusUpdates?: Partial<Source> } | null)?.nexusUpdates ?? {}) as Partial<Source>
  if (typeof feed !== 'string' || !/^https?:\/\/\S+$/.test(feed)) return null
  const known = Array.isArray(channels) ? channels.filter((one) => one === 'stable' || one === 'beta') : []
  if (!known.length || (platform === 'win32' && !publisher)) return null
  return { feed: feed.replace(/\/+$/, ''), channels: known, ...(publisher && { publisher }) }
}

/**
 * The app whose place this build takes, by its id, as its release wrote it (electron-builder.release.cjs): only one that
 * is installed over that app has it. Null: a build beside it, as all are today.
 */
export function replacesOf(pack: unknown): string | null {
  const { replaces } = ((pack as { nexusUpdates?: { replaces?: unknown } } | null)?.nexusUpdates ?? {})
  return typeof replaces === 'string' && replaces ? replaces : null
}

/** The .deb of a feed's files, for the browser. Only from the feed's own folder. */
export function debIn(files: readonly { url: string }[], folder: string): string | null {
  const base = `${folder.replace(/\/+$/, '')}/`
  const found = files.find(({ url }) => url.endsWith('.deb'))
  const url = found && URL.canParse(found.url, base) ? new URL(found.url, base).href : null
  return url?.startsWith(base) ? url : null
}

/** The name (CN) in a certificate's subject. */
export function nameIn(subject: unknown): string | null {
  const [, quoted, bare] = (typeof subject === 'string' && /(?:^|,\s*)CN=(?:"((?:[^"]|"")*)"|([^,]*))/.exec(subject)) || []
  return quoted?.replaceAll('""', '"') ?? bare?.trim() ?? null
}

const ASK = '$s = Get-AuthenticodeSignature -LiteralPath $env:NEXUS_UPDATE_FILE; @{ status = [int]$s.Status; subject = $s.SignerCertificate.Subject } | ConvertTo-Json -Compress'
const powershell = (file: string) =>
  new Promise<string>((resolve, reject) => {
    // A module path from a newer PowerShell would break this one.
    const { PSModulePath: _, ...env } = process.env
    const program = join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe')
    execFile(program, ['-NoProfile', '-NonInteractive', '-Command', ASK], { env: { ...env, NEXUS_UPDATE_FILE: file }, timeout: 60_000, windowsHide: true }, (error, out) => (error ? reject(error) : resolve(out)))
  })

/**
 * Windows: null when `file` has a valid signature of `publisher`, else why not. The updater's own check lets a file
 * through when the system cannot answer. This one does not.
 */
export async function notOurs(file: string, publisher: string, ask: (file: string) => Promise<string> = powershell): Promise<string | null> {
  try {
    const { status, subject } = JSON.parse(await ask(file)) as { status?: unknown; subject?: unknown }
    if (status !== 0) return `no valid signature (${String(status)})`
    const name = nameIn(subject)
    return name === publisher ? null : `the signature of ${name ?? 'nobody'}`
  } catch (error) {
    return `its signature could not be checked: ${(error as Error).message.split('\n')[0]}`
  }
}
