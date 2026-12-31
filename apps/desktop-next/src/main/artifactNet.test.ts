import { describe, expect, it, vi } from 'vitest'

const appendSwitch = vi.fn()
vi.mock('electron', () => ({ app: { commandLine: { appendSwitch } }, session: { fromPartition: vi.fn() } }))
const { allowFrame, artifactOrigin, guardArtifactSession, guardDnsHints, guardWebRtc, isFramed, NOWHERE, proxyFor } = await import('./artifactNet')

const fakeSession = () => ({ setProxy: vi.fn(() => Promise.resolve()) })
const contentsOf = (session: unknown) => ({ session, setWebRTCIPHandlingPolicy: vi.fn() })

describe('the window session reaches artifacts only', () => {
  it('sends everything else to a proxy that is not there, this computer included', () => {
    const { proxyRules, proxyBypassRules } = proxyFor(['https://pages.example.com', 'https://frames.example.com:8443'])
    expect(proxyRules).toBe(NOWHERE)
    const bypass = proxyBypassRules.split(',')
    expect(bypass).toContain('pages.example.com')
    expect(bypass).toContain('frames.example.com:8443')
    expect(bypass).toContain('cdn.jsdelivr.net')
    expect(bypass).toContain('fonts.gstatic.com')
    // First, or Chromium ignores a listed loopback host (measured in Electron 45).
    expect(bypass[0]).toBe('<-loopback>')
    expect(bypass).not.toContain('localhost')
  })

  it('takes only an https address without a name or password as an artifact', () => {
    expect(artifactOrigin('https://pages.example.com/p/1?sig=x#nx-slide=2')).toBe('https://pages.example.com')
    expect(artifactOrigin('http://pages.example.com/p/1')).toBeNull()
    expect(artifactOrigin('data:text/html,hi')).toBeNull()
    expect(artifactOrigin('https://user:pw@pages.example.com/')).toBeNull()
    expect(artifactOrigin('not a url')).toBeNull()
    expect(artifactOrigin(42)).toBeNull()
  })

  it('lets a frame go only to an origin that the app framed, and adds it to the proxy rules first', async () => {
    const own = fakeSession()
    await guardArtifactSession(own as never, ['localhost:5173'])
    expect(own.setProxy).toHaveBeenLastCalledWith(expect.objectContaining({ proxyRules: NOWHERE, proxyBypassRules: expect.stringContaining('localhost:5173') }))

    expect(isFramed('https://pages.example.com/p/1')).toBe(false)
    expect(await allowFrame('https://pages.example.com/p/1?sig=a')).toBe(true)
    expect(own.setProxy).toHaveBeenLastCalledWith(expect.objectContaining({ proxyBypassRules: expect.stringContaining('pages.example.com') }))
    expect(isFramed('https://pages.example.com/p/2')).toBe(true)
    expect(isFramed('https://evil.example.net/?data=secret')).toBe(false)
    expect(isFramed('https://pages.example.com.evil.example.net/')).toBe(false)

    const calls = own.setProxy.mock.calls.length
    await allowFrame('https://pages.example.com/p/3')
    expect(own.setProxy.mock.calls.length).toBe(calls)

    expect(await allowFrame('http://evil.example.net/')).toBe(false)
    expect(isFramed('http://evil.example.net/')).toBe(false)
  })

  it('lets nothing through when the proxy rules fail to change', async () => {
    const own = { setProxy: vi.fn(() => Promise.resolve()) }
    await guardArtifactSession(own as never)
    own.setProxy.mockImplementationOnce(() => Promise.reject(new Error('no')))
    await expect(allowFrame('https://broken.example.org/p')).rejects.toThrow('no')
    expect(isFramed('https://broken.example.org/p')).toBe(false)
    // The next try changes the rules again, and counts only once they changed.
    expect(await allowFrame('https://broken.example.org/p')).toBe(true)
    expect(isFramed('https://broken.example.org/p')).toBe(true)
  })

  it('changes the rules once for frames that open together, and keeps every origin', async () => {
    let release = () => {}
    const own = { setProxy: vi.fn(() => Promise.resolve()) }
    await guardArtifactSession(own as never)
    own.setProxy.mockImplementationOnce(() => new Promise<void>((done) => (release = done)))
    const first = allowFrame('https://one.example.org/a')
    const again = allowFrame('https://one.example.org/b')
    const other = allowFrame('https://two.example.org/a')
    expect(isFramed('https://one.example.org/a')).toBe(false)
    await vi.waitFor(() => expect(own.setProxy).toHaveBeenCalledTimes(2))
    release()
    expect(await Promise.all([first, again, other])).toEqual([true, true, true])
    const last = own.setProxy.mock.calls.at(-1) as unknown as [{ proxyBypassRules: string }]
    expect(last[0].proxyBypassRules).toContain('one.example.org')
    expect(last[0].proxyBypassRules).toContain('two.example.org')
    expect(own.setProxy).toHaveBeenCalledTimes(3)
  })

  it('turns off the DNS hints of every page, which look names up past the proxy', () => {
    guardDnsHints()
    // Blink reads its settings from this switch in each renderer; the name must be one Blink knows.
    const [name, value] = appendSwitch.mock.calls[0] as [string, string]
    expect(name).toBe('blink-settings')
    expect(value.split(',')).toContain('dnsPrefetchingEnabled=false')
  })

  it('keeps WebRTC to the proxy in the window session, and leaves other sessions alone', async () => {
    const own = fakeSession()
    await guardArtifactSession(own as never)
    const window = contentsOf(own)
    const tab = contentsOf(fakeSession())
    guardWebRtc(window as never)
    guardWebRtc(tab as never)
    expect(window.setWebRTCIPHandlingPolicy).toHaveBeenCalledWith('disable_non_proxied_udp')
    expect(tab.setWebRTCIPHandlingPolicy).not.toHaveBeenCalled()
  })
})
