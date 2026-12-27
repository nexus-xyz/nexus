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
