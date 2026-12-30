import { execFile } from 'node:child_process'
import { join } from 'node:path'
import { keyOf } from './signature'

// Where a build takes its updates from, and on Windows and Linux whether a download is really ours.

export type Channel = 'stable' | 'beta'
/** `<feed>/latest*.yml`, and the public keys (minisign, in base64) whose signature its files need: ./signature.ts. */
export interface Feed {
  feed: string
  keys: string[]
}
export interface Source {
  channels: Partial<Record<Channel, Feed>>
  /** Windows, once Nexus has a certificate there: the name in it. A download then needs that signature too. */
  publisher?: string
}

/**
 * What a release writes into its own package.json (electron-builder.release.cjs), inside the part of the app that is
 * checked at each start. Null: a build that nobody released. It has no updates. On Windows and Linux neither has a
 * channel without a key: the system does not say whose a program is, so without it anything would be installed.
 */
export function sourceOf(pack: unknown, platform = process.platform): Source | null {
  const { channels, publisher } = ((pack as { nexusUpdates?: { channels?: Record<string, Partial<Feed> | undefined>; publisher?: unknown } } | null)?.nexusUpdates ?? {})
  const known: Source['channels'] = {}
  for (const name of ['stable', 'beta'] as const) {
    const { feed, keys } = channels?.[name] ?? {}
    if (typeof feed !== 'string' || !/^https?:\/\/\S+$/.test(feed)) continue
    const good = Array.isArray(keys) ? keys.filter((one) => typeof one === 'string' && keyOf(one)) : []
    if (good.length || platform === 'darwin') known[name] = { feed: feed.replace(/\/+$/, ''), keys: good }
  }
  return Object.keys(known).length ? { channels: known, ...(typeof publisher === 'string' && publisher && { publisher }) } : null
}

const versionIn = (feed: string | null, shape: RegExp) => shape.exec(feed ?? '')?.slice(1).map(Number)
/**
 * Beta reads both feeds and takes the newer release, so nobody there falls behind stable, and whoever chose it gets the
 * next beta after a stable one. `latest*.yml` of each, or null when it did not answer. A release comes after its betas.
 */
export function newerFeed(stable: string | null, beta: string | null): Channel {
  const released = versionIn(stable, /^version: (\d+)\.(\d+)\.(\d+)$/m)
  const tried = versionIn(beta, /^version: (\d+)\.(\d+)\.(\d+)-beta\.\d+$/m)
  if (!released || !tried) return released ? 'stable' : 'beta'
  const at = released.findIndex((part, i) => part !== tried[i])
  return at < 0 || released[at]! > tried[at]! ? 'stable' : 'beta'
}

/**
 * The app whose place this build takes, by its id, as its release wrote it (electron-builder.release.cjs): only one that
 * is installed over that app has it. Null: a build beside it.
 */
export function replacesOf(pack: unknown): string | null {
  const { replaces } = ((pack as { nexusUpdates?: { replaces?: unknown } } | null)?.nexusUpdates ?? {})
  return typeof replaces === 'string' && replaces ? replaces : null
}

/** The .deb of a feed's files, for the browser. Only from where the channel's versions are: the feed's folder is one of them. */
export function debIn(files: readonly { url: string }[], folder: string): string | null {
  const base = `${folder.replace(/\/+$/, '')}/`
  const found = files.find(({ url }) => url.endsWith('.deb'))
  const url = found && URL.canParse(found.url, base) ? new URL(found.url, base).href : null
  return url?.startsWith(new URL('..', base).href) ? url : null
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
