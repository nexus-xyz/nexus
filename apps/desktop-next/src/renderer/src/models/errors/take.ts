import { call, on } from '@/services/platform'
import { reportSeen } from '.'

/** Main and the host have no way to send: one window of the desktop app takes what they saw. */
export function takeErrors() {
  const take = () => void call('app.takeErrors').then((seen) => seen.length && reportSeen(seen), () => {})
  on('app.errorSeen', take)
  take()
}
