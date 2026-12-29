import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Account } from '@shared/contract'
import { configDir } from './paths'

// Whose the sign-in is, as Gateway last said it. Offline the app needs it to find what this device keeps for the
// person. It goes with one token, known by its hash: the token itself is never here.

interface Kept {
  sign: string
  account: Account
}
const file = () => join(configDir(), 'last-account.json')
const signOf = (token: string) => createHash('sha256').update(token).digest('hex')

export function keepAccount(token: string | null, account: Account) {
  if (!token) return
  try {
    mkdirSync(configDir(), { recursive: true, mode: 0o700 })
    writeFileSync(file(), JSON.stringify({ sign: signOf(token), account } satisfies Kept), { mode: 0o600 })
  } catch {
    // Offline the next start does not know the person then, and shows nothing of theirs.
  }
}

export function keptAccount(token: string): Account | undefined {
  try {
    const { sign, account } = JSON.parse(readFileSync(file(), 'utf8')) as Kept
    return sign === signOf(token) ? account : undefined
  } catch {
    return undefined
  }
}

export const forgetAccount = () => rmSync(file(), { force: true })

/**
 * When the person last finished a sign-in to `gateway` here, in Unix ms: "Enable Remote control on this computer?" takes
 * a yes only within 18 hours of one (./remote.ts). A kept sign-in at a start is no new one.
 */
const signedInFile = () => join(configDir(), 'last-sign-in.json')
export function keepSignedIn(gateway: string, at = Date.now()) {
  try {
    mkdirSync(configDir(), { recursive: true, mode: 0o700 })
    writeFileSync(signedInFile(), JSON.stringify({ gateway, at }), { mode: 0o600 })
  } catch {
    // Remote control then asks the person to sign in again before it turns on.
  }
}
export function signedInAt(gateway: string): number | null {
  try {
    const kept = JSON.parse(readFileSync(signedInFile(), 'utf8')) as { gateway?: unknown; at?: unknown }
    return kept.gateway === gateway && typeof kept.at === 'number' ? kept.at : null
  } catch {
    return null
  }
}

/**
 * The organization that a person last had open here. The browser's sign-in page knows only the one that the browser had
 * open, so a new sign-in goes back to this one (./auth.ts). It stays after a sign-out: the person by a hash, no name.
 */
const lastOrgFile = () => join(configDir(), 'last-organization.json')
export function keepLastOrg({ gateway, user, org }: Account) {
  if (!user || !org) return
  try {
    mkdirSync(configDir(), { recursive: true, mode: 0o700 })
    writeFileSync(lastOrgFile(), JSON.stringify({ person: signOf(`${gateway} ${user}`), org }), { mode: 0o600 })
  } catch {
    // The next sign-in opens the browser's organization then.
  }
}
export function lastOrg({ gateway, user }: Account): string | undefined {
  try {
    const kept = JSON.parse(readFileSync(lastOrgFile(), 'utf8')) as { person?: unknown; org?: unknown }
    return user && kept.person === signOf(`${gateway} ${user}`) && typeof kept.org === 'string' ? kept.org : undefined
  } catch {
    return undefined
  }
}

/**
 * The service on this computer may keep a sign-in of its own (`signInEngine` with `keep`, ./local.ts). Noted before it
 * is asked to, and gone once it said that it forgot. So a sign-out that could not reach it is made up for later. Not in
 * the engine's folder: agents work there.
 */
const keptFile = () => join(configDir(), 'engine-keeps-sign-in')
export const engineKeeps = () => existsSync(keptFile())
export function keepsNow() {
  if (engineKeeps()) return
  mkdirSync(configDir(), { recursive: true, mode: 0o700 })
  writeFileSync(keptFile(), '', { mode: 0o600 })
}
export const keepsNoMore = () => rmSync(keptFile(), { force: true })

/**
 * Why nobody is signed in, for the next start. The person's own choice: `out` (they signed out) or `none` (they go on
 * without an account). Or not theirs: the sign-in ended (`expired`), or Gateway did not take it this time (`refused`).
 */
export type Without = 'none' | 'out' | 'expired' | 'refused'
const REASONS: readonly unknown[] = ['none', 'out', 'expired', 'refused'] satisfies Without[]
const whyFile = () => join(configDir(), 'without-account.json')

export function keepWithout(why: Without | undefined) {
  try {
    if (!why) return rmSync(whyFile(), { force: true })
    mkdirSync(configDir(), { recursive: true, mode: 0o700 })
    writeFileSync(whyFile(), JSON.stringify({ why }), { mode: 0o600 })
  } catch {
    // The next start asks for a sign-in then.
  }
}

export function keptWithout(): Without | undefined {
  try {
    const { why } = JSON.parse(readFileSync(whyFile(), 'utf8')) as { why?: unknown }
    return REASONS.includes(why) ? (why as Without) : undefined
  } catch {
    return undefined
  }
}
