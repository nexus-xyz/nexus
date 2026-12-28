import { readJson, writeJson } from '@/services/persist'
import { call, platform } from '@/services/platform'
import { clientErrorOf } from '@shared/clientError'
import { type ErrorSeen, errorSeen, keyOf, tellNow } from '@shared/errorReport'
import { useAccount } from '../account'
import { useNavigation } from '../navigation'
import { onScopeReset, samePerson } from '../scope'
import { mayReport, TOLD } from './choice'

const MOST = 20
/** A burst goes as one call. */
const TOGETHER = 2_000
const AGAIN = 5 * 60_000
const TRIES = 3

/** In memory only: what cannot be sent while the page is open is lost. */
let waiting: ErrorSeen[] = []
/** Written down as told, and not taken yet. */
const onTheWay = new WeakSet<ErrorSeen>()
let timer: ReturnType<typeof setTimeout> | undefined
let sending = false
let tries = 0

/** The folder of our build: this file is in it. `boot.js` lies beside it. */
const folder = import.meta.url.replace(/(assets\/)?[^/]*$/, '')

export function saw(error: unknown, fatal: boolean, caught: boolean) {
  const seen = errorSeen(error, { folder, fatal })
  if (seen) add([{ ...seen, caught, view: useNavigation.getState().route.name }])
}

export function add(seen: ErrorSeen[]) {
  const fresh = seen.filter((one, at) => ![...waiting, ...seen.slice(0, at)].some((other) => keyOf(other) === keyOf(one)))
  waiting = [...waiting, ...fresh].slice(-MOST)
  later(TOGETHER)
}

function later(ms: number) {
  if (waiting.length === 0) return
  timer ??= setTimeout(() => {
    timer = undefined
    void send()
  }, ms)
}

async function send() {
  // Whose it is nobody knows yet: the sign-in asks again.
  if (sending || waiting.length === 0 || useAccount.getState().auth.status !== 'signed-in') return
  sending = true
  const batch = waiting
  const still = samePerson()
  try {
    // Asked each time: what the organization turned off a minute ago is off.
    const { errorLock } = await call('org.settings')
    if (!still()) return
    const may = { crash: await mayReport(errorLock, 'crash'), error: await mayReport(errorLock, 'error') }
    if (!still()) return
    let told = readJson<Record<string, number>>(TOLD, {}, (value): value is Record<string, number> => typeof value === 'object' && value !== null)
    const errors = batch.filter((one) => {
      if (!may[one.kind]) return false
      if (onTheWay.has(one)) return true
      const next = tellNow(told, keyOf(one), Date.now())
      if (!next) return false
      told = next
      onTheWay.add(one)
      return true
    })
    if (errors.length) {
      // First: a page that breaks at once and loads again does not send it again.
      writeJson(TOLD, told)
      const { version, system } = await call('app.info')
      if (!still()) return
      if (platform().has.desktop) await call('errors.send', { errors, version, system })
      else await call('errors.tell', { errors: errors.map((one) => clientErrorOf(one, version, navigator.userAgent)) })
    }
    waiting = waiting.filter((one) => !batch.includes(one))
    tries = 0
  } catch (error) {
    const { status = 0 } = error as { status?: number }
    // A refusal stays one, "too many" too, and a server that cannot take it now is not asked for ever.
    if ((status >= 400 && status < 500) || ++tries >= TRIES) {
      waiting = []
      tries = 0
    }
  } finally {
    sending = false
    later(tries ? AGAIN * tries : TOGETHER)
  }
}

useAccount.subscribe(({ auth }, was) => auth.status === 'signed-in' && was.auth.status !== 'signed-in' && later(TOGETHER))
// What broke under one person never goes under the next.
onScopeReset((first) => {
  if (!first) waiting = []
})
