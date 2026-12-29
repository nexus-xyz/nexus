import type { RemoteView } from '@shared/contract'
import { signIn } from '@/models/account'
import { call } from '@/services/platform'
import { take } from './state'

// What the person does about Remote control. Each answer is the engine's new state, which the window takes at once.

const then = async (answer: Promise<RemoteView>) => {
  const view = await answer
  take(view)
  return view
}

/**
 * On, in one press: the first time it is the person's yes to "Enable Remote control on this computer?", which needs a
 * sign-in in the last 18 hours. An older one signs in again first, in the browser, and then it turns on.
 */
export async function turnOn(view: RemoteView | null): Promise<RemoteView> {
  if (view?.control?.consent === true) return then(call('remote.set', { enabled: true }))
  if (!view?.freshSignIn) await signIn()
  return then(call('remote.answer', { accept: true }))
}

export const turnOff = () => then(call('remote.set', { enabled: false }))
export const sameNetwork = (on: boolean) => then(call('remote.sameNetwork', { on }))
export const answerDevice = (deviceId: string, answer: 'allow' | 'decline' | 'remove') => then(call('remote.controller', { deviceId, answer }))
export const notNow = (deviceId: string) => then(call('remote.dismiss', { deviceId }))
export const requestApproval = () => then(call('remote.requestApproval'))
export const confirmApprover = (approverId: string) => then(call('remote.confirmApprover', { approverId }))
export const trustGateway = () => then(call('remote.trustGateway'))
/** Answers the approved device's name. */
export async function approveDevice(code: string): Promise<string> {
  const { view, approved } = await call('remote.approveDevice', { code })
  take(view)
  return approved
}
