import type { RemoteApi } from '@shared/contract'
import type { Handlers } from './types'

export const remoteHandlers: Handlers<keyof RemoteApi> = {
  'remote.view': ({ devices }, { remote }) => remote.view(devices),
  'remote.set': ({ enabled }, { remote }) => remote.set(enabled),
  'remote.answer': ({ accept }, { remote }) => remote.answer(accept),
  'remote.sameNetwork': ({ on }, { remote }) => remote.sameNetwork(on),
  'remote.controller': ({ deviceId, answer }, { remote }) => remote.controller(deviceId, answer),
  'remote.dismiss': ({ deviceId }, { remote }) => remote.dismiss(deviceId),
  'remote.requestApproval': (_params, { remote }) => remote.requestApproval(),
  'remote.controlledFrom': ({ session }, { remote }) => remote.controlledFrom(session),
}
