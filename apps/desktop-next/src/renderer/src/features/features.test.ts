import { beforeAll, describe, expect, it } from 'vitest'
import { normalKeys } from '@/models/keys'
import { pathOf, routeOf, routes } from '@/models/navigation'
import { commands, slotEntries, tools } from '@/models/registry'
import { setPlatform } from '@/services/platform'

// Every feature together: what one registers must not get in the way of another.

beforeAll(async () => {
  setPlatform({ os: 'linux', has: {} } as never)
  await Promise.all(Object.values(import.meta.glob(['./*/register.ts', './*/settingsPages.ts'])).map((load) => load()))
  // On a busy computer it takes a while to read every feature.
}, 60_000)

describe('features', () => {
  it('give each shortcut to one command', () => {
    const keys = commands.all().flatMap(({ id, keys }) => (keys ? [[normalKeys(keys), id]] : []))
    const twice = keys.filter(([one], at) => keys.findIndex(([other]) => other === one) !== at)
    expect(twice).toEqual([])
  })

  it('register the views, tools and commands that the shell counts on', () => {
    for (const id of ['sidebar.toggle', 'palette.open', 'session.new', 'nav.back', 'nav.forward']) expect(commands.get(id), id).toBeDefined()
    for (const id of ['changes', 'files']) expect(tools.get(id), id).toBeDefined()
    expect(tools.get('about'), 'the developer sample').toBeUndefined()
    expect(slotEntries.all().length).toBeGreaterThan(0)
  })

  it('have an address for every view, and read it back', () => {
    for (const { id, path } of routes.all()) {
      const params = Object.fromEntries([...path.matchAll(/:(\w+)/g)].map(([, name]) => [name, 'a/b c?']))
      const route = { name: id, params } as never
      expect(routeOf(pathOf(route))).toEqual(route)
    }
    expect(routeOf('/nowhere/at/all')).toBeUndefined()
    expect(routeOf('/session/%')).toBeUndefined()
  })
})
