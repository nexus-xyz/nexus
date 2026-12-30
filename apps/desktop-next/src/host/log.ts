import type { HostToMain } from '@shared/ipc'
import { withoutTokens } from '@shared/planToken'

export function toMain(msg: HostToMain) {
  process.parentPort?.postMessage(msg)
}

export function log(level: 'info' | 'warn' | 'error', message: string) {
  toMain({ kind: 'log', level, message: withoutTokens(message) })
}
