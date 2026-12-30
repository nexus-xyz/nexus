import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { app } from 'electron'

// What an administrator set on this computer. The keys and places are the desktop app's (crates/nexus-desktop-core
// policy.rs): macOS preferences, the Windows policy key, nothing on Linux.

const isOff = (value: string) => /^(0+|0x0+|false|no|off|disabled)$/i.test(value.trim())
const isOn = (value: string) => /^(-?\d+|0x[\da-f]+|true|yes|on|enabled)$/i.test(value.trim())

const NAMES = ['AllowLocalCache', 'Organization', 'AllowOrganizationSwitching', 'HooksEnabled'] as const
type Name = (typeof NAMES)[number]
/** `forced`: those that only an administrator could write. */
type Found = Partial<Record<Name, string>> & { forced?: readonly Name[] }

const run = promisify(execFile)
const says = (command: string, args: string[]) => run(command, args, { encoding: 'utf8', windowsHide: true, timeout: 20_000 }).then(({ stdout }) => stdout, () => '')

/** The computer's own key goes before the person's. Only an administrator writes in either. */
async function registry(): Promise<Found> {
  const [own = '', computer = ''] = await Promise.all(['HKCU', 'HKLM'].map((hive) => says('reg', ['query', `${hive}\\Software\\Policies\\Nexus`])))
  const found: Found = { forced: NAMES }
  for (const [, name, value] of [own, computer].flatMap((text) => [...text.matchAll(/^\s+(\w+)\s+REG_\w+[ \t]+(.*)$/gm)])) {
    const known = NAMES.find((one) => one.toLowerCase() === name!.toLowerCase())
    if (known) found[known] = value!.trim()
  }
  return found
}

/** macOS preferences of the desktop app's domain, with what a configuration profile forces over the person's own. */
async function preferences(): Promise<Found> {
  const script = `ObjC.import('Foundation'); const all = $.NSUserDefaults.alloc.initWithSuiteName('xyz.nexus.mac'); const found = {}; for (const name of ${JSON.stringify(NAMES)}) { const value = all.objectForKey(name); if (value.isNil()) continue; found[name] = String(ObjC.unwrap(value)); if (all.objectIsForcedForKeyInDomain(name, 'xyz.nexus.mac')) found.forced = [...(found.forced ?? []), name] }; JSON.stringify(found)`
  try {
    return JSON.parse(await says('/usr/bin/osascript', ['-l', 'JavaScript', '-e', script])) as Found
  } catch {
    // What must not be missed, asked in the system's plain way.
    const value = (await says('/usr/bin/defaults', ['read', 'xyz.nexus.mac', 'AllowLocalCache'])).trim()
    return value ? { AllowLocalCache: value } : {}
  }
}

export interface Policy {
  /** `AllowLocalCache`: off, the app writes no file the person works on to this computer, and no session is on it. */
  localSaving: boolean
  /** `HooksEnabled`: off, no hook runs here. */
  hooks: boolean
  /** `Organization` and `AllowOrganizationSwitching`: the organization this computer is for, and whether it may leave. */
  organization: { pinned?: string; switching: boolean }
}
/** `made`: a check's own, in place of what is on this computer. */
export async function readPolicy(os: NodeJS.Platform = process.platform, made?: string): Promise<Policy> {
  const found: Found = made ? (JSON.parse(made) as Found) : os === 'darwin' ? await preferences() : os === 'win32' ? await registry() : {}
  const on = (name: Name) => {
    const value = found[name]
    if (value === undefined) return true
    // The administrator set something that nobody can read: then it is off, as in today's Desktop.
    return !isOff(value) && (isOn(value) || !found.forced?.includes(name))
  }
  return { localSaving: on('AllowLocalCache'), hooks: on('HooksEnabled'), organization: { pinned: found.Organization?.trim() || undefined, switching: on('AllowOrganizationSwitching') } }
}

let read: Promise<Policy> | undefined
/** Read once, at the start (index.ts), without holding up a window, a menu or a key. */
export const policy = () => (read ??= readPolicy(process.platform, app.isPackaged ? undefined : process.env.NEXUS_ELECTRON_POLICY))
