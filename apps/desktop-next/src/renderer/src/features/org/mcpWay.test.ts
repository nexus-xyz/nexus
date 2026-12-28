import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const platform = vi.hoisted(() => ({ localEngine: true }))
vi.mock('@/services/platform', () => ({ platform: () => ({ has: { localEngine: platform.localEngine } }), call: vi.fn() }))

import { CustomMcp } from './CustomMcp'
import { customMcpWay, DOWNLOAD } from './mcpWay'

describe('the way to a custom MCP server', () => {
  beforeEach(() => void (platform.localEngine = true))
  it('opens MCP servers in Settings in the desktop app', () => {
    expect(customMcpWay(true)).toEqual({ label: 'Custom MCP server', hint: 'Add your own server in Settings.', opensSettings: true })
    const view = renderToStaticMarkup(createElement(CustomMcp))
    expect(view).toContain('Add your own server in Settings.')
    expect(view).toContain('<button type="button"')
    expect(view).not.toContain('Download')
  })
  it('says that MCP servers need the desktop app in a browser, with its download', () => {
    expect(customMcpWay(false)).toEqual({ label: 'Custom MCP server', hint: 'MCP servers need the desktop app.', opensSettings: false, download: DOWNLOAD })
    expect(DOWNLOAD).toBe('https://nexus.inc/download')
    platform.localEngine = false
    const view = renderToStaticMarkup(createElement(CustomMcp))
    expect(view).toContain('MCP servers need the desktop app.')
    expect(view).toContain('aria-label="Download Nexus for desktop"')
    expect(view).toContain('>Download</button>')
  })
})
