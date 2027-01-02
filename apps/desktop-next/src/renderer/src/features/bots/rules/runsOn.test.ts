import { expect, it } from 'vitest'
import { placesFor, runsOnFor } from './runsOn'

const mine = { owner: 'person', desktop: true, served: true } as const

it('a new bot runs in the cloud until the person picks', () => {
  expect(runsOnFor(undefined, placesFor(mine))).toBe('cloud')
})

it("a personal bot may run on this computer, in the desktop app, where the server serves local bots' conversations", () => {
  expect(placesFor(mine)).toEqual(['cloud', 'local'])
  expect(runsOnFor('local', placesFor(mine))).toBe('local')
})

it('a company bot, the website, or a server without local conversations keep the cloud, also after a pick', () => {
  for (const where of [{ ...mine, owner: 'company' }, { ...mine, desktop: false }, { ...mine, served: false }] as const) {
    expect(placesFor(where)).toEqual(['cloud'])
    expect(runsOnFor('local', placesFor(where))).toBe('cloud')
  }
})
