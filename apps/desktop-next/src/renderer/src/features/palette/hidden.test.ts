import { afterEach, describe, expect, it } from 'vitest'
import { Globe } from 'lucide-react'
import { commands, defineCommand, defineMenuItem, defineRailTab, defineTool, menuEntries, part, railTabs, setArrangement, tools } from '@/models/registry'
import { hiddenGroup } from './hidden'

defineCommand({ id: 'test.terminal', label: 'Show the test terminal', run: () => {} })
defineCommand({ id: 'test.settings', label: 'Test settings', fixed: true, run: () => {} })
defineMenuItem({ id: 'test.menu', menu: 'session', label: 'Test item', run: () => {} })
defineTool({ id: 'test.browser', label: 'Test browser', icon: Globe, component: part(() => Promise.resolve(() => null)) })
defineRailTab({ id: 'test.channels', label: 'Test channels', icon: Globe, list: part(() => Promise.resolve(() => null)), routes: [], open: () => {} })

afterEach(() => setArrangement(null))
const shown = () => ({ commands: commands.all(), menus: menuEntries.all(), tools: tools.all(), rail: railTabs.all() })

describe('the palette', () => {
  it('lists nothing as hidden without a layout', () => {
    expect(hiddenGroup('s1', true, shown()).items).toEqual([])
  })

  it('still finds what a layout hides, under its own head', () => {
    setArrangement({ hide: ['command:test.terminal', 'command:test.settings', 'menu:test.menu', 'tool:test.browser', 'rail:test.channels'] })
    expect(commands.all().map(({ id }) => id)).not.toContain('test.terminal')
    expect(tools.all().map(({ id }) => id)).not.toContain('test.browser')
    expect(railTabs.all().map(({ id }) => id)).not.toContain('test.channels')
    const group = hiddenGroup('s1', true, shown())
    expect(group.head).toBe('Hidden by this layout')
    expect(group.items.map(({ id }) => id)).toEqual(['test.terminal', 'test.menu', 'tool.test.browser', 'rail.test.channels'])
    // A session's menu and its side pane need a session.
    expect(hiddenGroup(undefined, true, shown()).items.map(({ id }) => id)).toEqual(['test.terminal', 'rail.test.channels'])
  })
})
