import { describe, expect, it } from 'vitest'
import { uiUrlFor, webSite } from './webUrl'

const site = (gateway: string, sources?: Parameters<typeof uiUrlFor>[1]) => webSite(uiUrlFor(gateway, sources))

describe('the web app’s address', () => {
  it('is not the API host', () => {
    expect(site('https://api.nexus.inc/')).toBe('https://nexus.inc')
    expect(site('http://localhost:3100')).toBe('http://localhost:3000')
    expect(site('https://nexus.acme.example')).toBe('https://nexus.acme.example')
  })
  it('is a company’s own when it set one', () => {
    expect(site('https://api.nexus.inc', { saved: 'https://ui.acme.example/app/' })).toBe('https://ui.acme.example')
    expect(site('https://api.nexus.inc', { managed: 'https://managed.example', saved: 'https://ui.acme.example' })).toBe('https://managed.example')
  })
  it('takes NEXUS_UI_URL only for the Gateway it was set with', () => {
    const env = { NEXUS_URL: 'https://gw.acme.example', NEXUS_UI_URL: 'https://ui.acme.example/app' }
    expect(site('https://gw.acme.example', { env })).toBe('https://ui.acme.example')
    expect(site('https://api.nexus.inc', { env })).toBe('https://nexus.inc')
  })
})
