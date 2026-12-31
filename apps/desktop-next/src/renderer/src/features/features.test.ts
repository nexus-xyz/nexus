import { beforeAll, describe, expect, it } from 'vitest'
import { normalKeys } from '@/models/keys'
import { pathOf, routeOf, routes } from '@/models/navigation'
import { commands, menuEntries, type MenuEntry, PUBLIC_IDS, railTabs, setArrangement, type SlotEntry, slotEntries, tools } from '@/models/registry'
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

  it('keep what must stay reachable where it is, whatever a layout hides or moves', () => {
    const arranged = [commands, tools, menuEntries, slotEntries, railTabs] as const
    const before = arranged.map((registry) => registry.all())
    for (const [at, registry] of arranged.entries()) expect(registry.every(), 'no layout, no change').toBe(before[at])
    const names = ['command', 'tool', 'menu', 'slot', 'rail']
    const everything = before.flatMap((items, at) => items.map(({ id }) => `${names[at]}:${id}`))
    setArrangement({ hide: everything, order: [...everything].reverse() })
    try {
      for (const [at, registry] of arranged.entries()) {
        const fixed = before[at]!.filter((item) => item.fixed)
        expect(registry.all()).toEqual(fixed)
      }
      for (const id of ['settings.open', 'palette.open', 'account.switch', 'session.allow', 'inbox.open', 'interface.restore']) expect(commands.all().map((one) => one.id), id).toContain(id)
      for (const id of ['work', 'inbox']) expect(railTabs.all().map((one) => one.id), id).toContain(id)
      const slots = slotEntries.all() as unknown as SlotEntry[]
      for (const one of before[3] as unknown as SlotEntry[]) if (one.slot === 'session.tray' || one.slot === 'home.setup') expect(slots, one.id).toContain(one)
      const menus = menuEntries.all() as unknown as MenuEntry[]
      for (const one of before[2] as unknown as MenuEntry[]) if (one.menu !== 'session') expect(menus, one.id).toContain(one)
    } finally {
      setArrangement(null)
    }
    for (const [at, registry] of arranged.entries()) expect(registry.all().map(({ id }) => id)).toEqual(before[at]!.map(({ id }) => id))
  })

  it('register every id that a layout may name (docs/ARRANGEMENT.md)', () => {
    const registries = { command: commands, tool: tools, menu: menuEntries, slot: slotEntries, rail: railTabs }
    for (const qualified of PUBLIC_IDS) {
      const [name, id] = [qualified.slice(0, qualified.indexOf(':')), qualified.slice(qualified.indexOf(':') + 1)]
      expect(registries[name as keyof typeof registries]?.get(id), qualified).toBeDefined()
    }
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
