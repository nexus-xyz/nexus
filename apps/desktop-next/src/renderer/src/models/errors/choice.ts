import { useQuery } from '@tanstack/react-query'
import { useEffect } from 'react'
import { forget, onOtherWindow, readJson, writeJson } from '@/services/persist'
import { call, platform } from '@/services/platform'
import type { ErrorSeen } from '@shared/errorReport'
import type { OrgSettings } from '@shared/rest/org'
import { useSignedIn } from '../account'
import { deviceStore } from '../scope'

// Who decides what is sent: the person on this device, and the organization's lock, which wins. When nobody chose, the
// desktop app asks after a crash and sends nothing by itself, as PRIVACY.md of today's app promises. It has a switch for
// crashes and one for other errors: today's app asks about crashes alone, so a yes given there is a yes to those alone.
// A browser has the one switch of the website's own Settings page: the same key, 1 or 0, and on when nobody chose.

/** What was seen: a crash, or an error that ended nothing outside its page. */
type Kind = ErrorSeen['kind']
const KEYS = { crash: 'errorReports', error: 'errorReports.others' }
const chosen = (kind: Kind) => {
  const kept = readJson<unknown>(KEYS[kind], null)
  return kept === null ? undefined : kept !== 0
}
const all = () => ({ crash: chosen('crash'), error: chosen('error') })
/** Undefined until it is known. */
const useChoice = deviceStore<Record<Kind, boolean | undefined>>(all)
onOtherWindow((key) => Object.values(KEYS).includes(key) && useChoice.setState(all()))

/** `error`: the desktop app's second switch. */
export function setErrorReports(on: boolean, kind: Kind = 'crash') {
  // What was told when helps nobody who wants none of it.
  if (!on) forget(TOLD)
  writeJson(KEYS[kind], on ? 1 : 0)
  useChoice.setState({ [kind]: on })
}

/** When each error was sent last. */
export const TOLD = 'errorReports.told'

let looked: Promise<void> | undefined
/** What the person chose about crashes in today's app holds here, until they choose here. */
async function takeOver() {
  const earlier = await call('app.earlierReports').catch(() => null)
  if (earlier !== null && chosen('crash') === undefined) setErrorReports(earlier)
}
async function ownChoice(kind: Kind): Promise<boolean> {
  if (!platform().has.desktop) return chosen('crash') ?? true
  if (kind === 'crash' && chosen(kind) === undefined) await (looked ??= takeOver())
  return chosen(kind) ?? false
}

export const mayReport = async (lock: OrgSettings['errorLock'], kind: Kind) => lock?.on ?? ownChoice(kind)

/** `on` is undefined until the organization answered. */
export function useErrorReports(kind: Kind = 'crash') {
  const signedIn = !!useSignedIn()
  const own = useChoice((s) => s[kind])
  useEffect(() => {
    if (own === undefined) void ownChoice(kind).then((on) => useChoice.setState({ [kind]: on }))
  }, [own, kind])
  const org = useQuery({ queryKey: ['org'], queryFn: () => call('org.settings'), enabled: signedIn, retry: false })
  const lock = signedIn ? org.data?.errorLock : undefined
  return { on: signedIn && org.isPending ? undefined : (lock?.on ?? own), lock: lock && `Locked by ${lock.by}` }
}
