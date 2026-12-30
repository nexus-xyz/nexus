import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { useBackground } from '@/features/backgrounds'
import { commands, currentArrangement, menuEntries, PUBLIC_IDS, railTabs, setArrangement, slotEntries, tools } from '@/models/registry'
import { setPlatform } from '@/services/platform'
import { chooseMode, forgetMode, MODES, type ModeId, sameArrangement, useMode } from './modes'

beforeAll(async () => {
  // Main with this one window: Restore asks it, and it pushes Restore back (as in restore.test.ts).
  const { restoreHere } = await import('@/models/interface')
  setPlatform({ os: 'linux', has: {}, call: async () => restoreHere() } as never)
  await Promise.all(Object.values(import.meta.glob(['../*/register.ts'])).map((load) => load()))
}, 60_000)

afterEach(() => {
  forgetMode()
  setArrangement(null)
  useBackground.setState({ pick: 'none', coloured: false })
})

const registries = { command: commands, tool: tools, menu: menuEntries, slot: slotEntries, rail: railTabs }
const ids = (mode: ModeId) => {
  const { hide = [], order = [] } = MODES[mode].arrangement as { hide?: readonly string[]; order?: readonly string[] }
  return [...hide, ...order]
}

describe('work modes', () => {
  it.each(Object.keys(MODES) as ModeId[])('%s names only public ids that a layout may move', (mode) => {
    for (const qualified of ids(mode)) {
      expect(PUBLIC_IDS, qualified).toContain(qualified)
      const [name, id] = [qualified.slice(0, qualified.indexOf(':')), qualified.slice(qualified.indexOf(':') + 1)]
      const entry = registries[name as keyof typeof registries].get(id)
      expect(entry, qualified).toBeDefined()
      expect(entry?.fixed, `${qualified} is fixed`).toBeUndefined()
    }
  })

  it('wears the layout and the background of the mode', () => {
    chooseMode('research')
    expect(currentArrangement()).toBe(MODES.research.arrangement)
    expect(useBackground.getState().pick).toBe('horizon')
    expect(tools.all().map(({ id }) => id)).not.toContain('changes')
    expect(tools.all()[0]?.id).toBe('browser')
    chooseMode('chat')
    expect(useBackground.getState().pick).toBe('meadow')
    expect(railTabs.all().map(({ id }) => id)).toContain('channels')
    chooseMode('review')
    expect(useBackground.getState().pick).toBe('none')
    expect(tools.all()[0]?.id).toBe('changes')
    expect(useMode.getState().mode).toBe('review')
  })

  it('None puts back the layout and background the person had, also after two modes', () => {
    const theirs = { hide: ['tool:artifacts'] }
    setArrangement(theirs)
    useBackground.setState({ pick: 'orbits' })
    chooseMode('research')
    chooseMode('chat')
    chooseMode('none')
    expect(currentArrangement()).toBe(theirs)
    expect(useBackground.getState().pick).toBe('orbits')
    expect(useMode.getState().mode).toBeUndefined()
  })

  it("compares layouts by value: after a restart the mode's layout is a copy, and None still puts back the person's", () => {
    const theirs = { hide: ['tool:artifacts'] }
    setArrangement(theirs)
    chooseMode('research')
    // As read back from disk: the same lists in another object.
    setArrangement(JSON.parse(JSON.stringify(MODES.research.arrangement)))
    chooseMode('none')
    expect(currentArrangement()).toBe(theirs)
    expect(sameArrangement(null, { hide: [], order: [] })).toBe(true)
    expect(sameArrangement(MODES.chat.arrangement, MODES.research.arrangement)).toBe(false)
  })

  it("leaves Meadow's colours as the person had them: Chat wears them, and None puts back the background with them", () => {
    useBackground.setState({ pick: 'orbits', coloured: true })
    chooseMode('chat')
    expect(useBackground.getState()).toMatchObject({ pick: 'meadow', coloured: true })
    expect(useMode.getState().before).toMatchObject({ background: 'orbits', coloured: true })
    chooseMode('review')
    chooseMode('none')
    expect(useBackground.getState()).toMatchObject({ pick: 'orbits', coloured: true })
  })

  it("keeps the colours the person changed while in a mode, and still puts back the art the mode chose", () => {
    useBackground.setState({ pick: 'orbits', coloured: true })
    chooseMode('chat')
    useBackground.setState({ coloured: false })
    chooseMode('none')
    expect(useBackground.getState()).toMatchObject({ pick: 'orbits', coloured: false })
  })

  it('keeps a background the person picked while in a mode', () => {
    chooseMode('chat')
    useBackground.setState({ pick: 'lattice' })
    chooseMode('none')
    expect(useBackground.getState().pick).toBe('lattice')
    expect(currentArrangement()).toBeNull()
  })

  it('Restore default interface leaves no mode and nothing to put back', () => {
    chooseMode('research')
    commands.get('interface.restore')!.run()
    expect(useMode.getState()).toEqual({})
    expect(currentArrangement()).toBeNull()
    expect(useBackground.getState().pick).toBe('none')
  })
})
