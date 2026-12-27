import { readJson, writeJson } from '@/services/persist'

/** Only these two can take over from each other: the others keep their own history. */
const SWITCHERS = ['claude', 'codex']
export const canSwitch = (from: string | null | undefined, to: string) => SWITCHERS.includes(from ?? '') && SWITCHERS.includes(to) && from !== to

export interface Asked {
  /** `subscription` (the person's plan) or `nexus` (the organization). */
  via: string
  skip: boolean
}
const KEY = 'handoff'
export const lastHandoff = () => readJson<Asked>(KEY, { via: 'subscription', skip: false })
export const keepHandoff = (asked: Asked) => writeJson(KEY, asked)
