import type { Choice } from '@shared/nexus-kit/protocol/types'
import { older } from '@/lib/older'
import type { Account } from './accounts'
import { type Pin, pinId, samePin, splitPin } from './pins'

export interface PickRow {
  key: string
  account: Account
  agent: string
  model: string
  name: string
  /** The digit that picks it. */
  digit?: number
  /** Why it cannot be picked. */
  why?: string
}

/** What one agent runs on one account. Undefined: it is not read yet. */
export interface Models {
  account: Account
  agent: string
  models: readonly Choice[] | undefined
  /** Why one of them cannot be picked, by its value. */
  whys?: Readonly<Record<string, string | undefined>>
}

/** Digits pick the first nine. */
const digits = (rows: PickRow[]) => rows.map((row, at) => (at < 9 ? { ...row, digit: at + 1 } : row))
const rowOf = (account: Account, agent: string, { value, name }: Choice, whys?: Models['whys']): PickRow => ({ key: `${account.key}/${pinId(agent, value)}`, account, agent, model: value, name, why: account.why ?? whys?.[value] })

/** The models of one account: those of each agent that runs on it. */
export const accountRows = (offers: readonly Models[], account: string): PickRow[] =>
  digits(offers.filter((one) => one.account.key === account).flatMap((one) => (one.models ?? []).map((model) => rowOf(one.account, one.agent, model, one.whys))))

/** The pins, as the person put them. One whose account or model is gone stays, and says so. */
export function pinRows(offers: readonly Models[], pins: readonly Pin[], accounts: readonly Account[]): PickRow[] {
  return digits(
    pins.flatMap((pin): PickRow[] => {
      const { agent, model } = splitPin(pin.id)
      const mine = offers.filter((one) => one.agent === agent && (pin.account === undefined || one.account.key === pin.account))
      const found = mine.find(({ models }) => models?.some(({ value }) => value === model)) ?? mine[0]
      const account = found?.account ?? accounts.find(({ key }) => key === pin.account)
      if (!account) return [{ key: `gone/${pin.account}/${pin.id}`, account: { key: pin.account ?? '', agent, name: '', about: '', limits: [] }, agent, model, name: pin.name, why: "This account isn't connected here." }]
      const here = found?.models?.find(({ value }) => value === model)
      const why = found?.models && !here ? 'Not available right now' : !found ? "Its agent isn't installed here" : undefined
      const row = rowOf(account, agent, { value: model, name: here?.name ?? pin.name }, found?.whys)
      return [{ ...row, why: row.why ?? why }]
    }),
  )
}

/** Every word has to match the model, its agent, or the account it is on. `current` comes first: Enter never changes who pays by surprise. */
export function foundRows(offers: readonly Models[], search: string, nameOf: (agent: string) => string, current: string): PickRow[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean)
  const first = [...offers.filter(({ account }) => account.key === current), ...offers.filter(({ account }) => account.key !== current)]
  return first.flatMap(({ account, agent, models, whys }) =>
    (models ?? []).flatMap((model) => {
      const text = `${model.name} ${model.value} ${nameOf(agent)} ${account.name} ${account.about} ${account.tag ?? ''}`.toLowerCase()
      return words.every((word) => text.includes(word)) ? [rowOf(account, agent, model, whys)] : []
    }),
  )
}

/** Shorter lists have no "Show more". */
const SHORT = 6
/** The older models of a long list, by their keys: those of which the same account has a newer one. Never `keep`. */
export function olderOf(rows: readonly PickRow[], keep: string | undefined): Set<string> {
  if (rows.length <= SHORT) return new Set()
  return older(rows.map(({ key, agent, name }) => ({ key, maker: agent, name })), keep)
}

/** The rows on screen, with their digits. */
export const shownRows = (rows: readonly PickRow[], older: ReadonlySet<string>, all: boolean) => (all || !older.size ? [...rows] : digits(rows.filter(({ key }) => !older.has(key)).map((row) => ({ ...row, digit: undefined }))))

export const isPinned = (pins: readonly Pin[], row: PickRow) => pins.some((pin) => samePin(pin, pinOf(row)))
export const pinOf = (row: PickRow): Pin => ({ id: pinId(row.agent, row.model), account: row.account.key, name: row.name })
