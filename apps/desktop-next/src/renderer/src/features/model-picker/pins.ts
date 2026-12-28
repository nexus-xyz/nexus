import { readJson, writeJson } from '@/services/persist'
import { deviceStore } from '@/models/scope'

// Models the person keeps at hand, as `agent/model` on an account, on this device. A digit picks one.

const KEY = 'pinned-models'
export const MOST = 9
export interface Pin {
  id: string
  name: string
  /** Who pays for it (accounts.ts). Absent, in pins from before accounts: the first that runs it. */
  account?: string
}
const valid = (value: unknown): value is Pin[] => Array.isArray(value) && value.every((one: Partial<Pin> | null) => typeof one?.id === 'string' && typeof one.name === 'string' && (one.account === undefined || typeof one.account === 'string'))

export const usePins = deviceStore<{ pins: readonly Pin[] }>(() => ({ pins: readJson<Pin[]>(KEY, [], valid).slice(0, MOST) }))

export const pinId = (agent: string, model: string) => `${agent}/${model}`
export function splitPin(id: string): { agent: string; model: string } {
  const at = id.indexOf('/')
  return { agent: id.slice(0, at), model: id.slice(at + 1) }
}
export const samePin = (a: Pin, b: Pin) => a.id === b.id && (a.account === b.account || a.account === undefined || b.account === undefined)

/** Pins or unpins. False: there are nine already. */
export function togglePin(pin: Pin): boolean {
  const { pins } = usePins.getState()
  const had = pins.some((one) => samePin(one, pin))
  if (!had && pins.length >= MOST) return false
  const next = had ? pins.filter((one) => !samePin(one, pin)) : [...pins, pin]
  usePins.setState({ pins: next })
  writeJson(KEY, next)
  return true
}
