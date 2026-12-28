import type { Device } from '@/services/microphone'
import { onOtherWindow, readJson, writeJson } from '@/services/persist'
import { deviceStore } from './scope'

// The microphone the person chose, for dictation and voice calls. It is this device's, whoever is signed in.

export type { Device } from '@/services/microphone'

const isDevice = (value: unknown): value is Device => typeof (value as Device | null)?.id === 'string' && typeof (value as Device).name === 'string'
const read = () => readJson<Device | undefined>('microphone', undefined, isDevice)

export const useMicrophone = deviceStore<{
  /** Undefined: the system's own. */
  chosen?: Device
}>(() => ({ chosen: read() }))
export function chooseMicrophone(chosen: Device | undefined) {
  useMicrophone.setState({ chosen })
  writeJson('microphone', chosen ?? null)
}
onOtherWindow((key) => key === 'microphone' && useMicrophone.setState({ chosen: read() }))

/** How many there were last time: a menu that opens before they are found keeps their room. */
export const seenBefore = () => readJson<number>('microphones-seen', 1, (value): value is number => Number.isInteger(value) && (value as number) >= 0 && (value as number) < 20)
export const keepSeen = (count: number) => writeJson('microphones-seen', count)

/** What the person reads when the microphone they chose is not connected. */
export const fellBack = (wanted: string, using: string) => `${wanted} isn't connected. Using ${using || 'the system default'}.`
