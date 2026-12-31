import { connect, createServer, type Socket } from 'node:net'
import { describe, expect, it, vi } from 'vitest'

// What the computer's own proxy settings say for an address, as `session.resolveProxy` answers. DIRECT by default.
const { routes, appendSwitch } = vi.hoisted(() => ({ routes: new Map<string, string>(), appendSwitch: vi.fn() }))
vi.mock('electron', () => ({
  app: { commandLine: { appendSwitch } },
  session: { fromPartition: vi.fn(() => ({ resolveProxy: async (url: string) => routes.get(url) ?? 'DIRECT' })) },
}))
const { allowFrame, artifactOrigin, guardArtifactSession, guardDnsHints, guardWebRtc, isFramed, mayTunnel, NOWHERE, proxyFor } = await import('./artifactNet')
const { goesDirect, hopsOf, startGate, targetOf } = await import('./artifactGate')

const fakeSession = () => ({ setProxy: vi.fn((_rules: { proxyRules: string; proxyBypassRules: string }) => Promise.resolve()) })
const contentsOf = (session: unknown) => ({ session, setWebRTCIPHandlingPolicy: vi.fn() })
const GATE = /^http:\/\/127\.0\.0\.1:\d+$/
/** A guarded session, once the gate has taken the place of the proxy that is not there. */
async function guarded(extra: string[] = []) {
  const own = fakeSession()
  await guardArtifactSession(own as never, extra)
  await vi.waitFor(() => expect(own.setProxy.mock.calls.at(-1)?.[0].proxyRules).toMatch(GATE))
  return own
}
const lastRules = (own: ReturnType<typeof fakeSession>) => own.setProxy.mock.calls.at(-1)![0]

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
    const own = await guarded(['localhost:5173'])
    expect(lastRules(own).proxyBypassRules).toContain('localhost:5173')

    expect(isFramed('https://pages.example.com/p/1')).toBe(false)
    expect(await allowFrame('https://pages.example.com/p/1?sig=a')).toBe(true)
    expect(lastRules(own).proxyBypassRules).toContain('pages.example.com')
    expect(isFramed('https://pages.example.com/p/2')).toBe(true)
    expect(isFramed('https://evil.example.net/?data=secret')).toBe(false)
    expect(isFramed('https://pages.example.com.evil.example.net/')).toBe(false)

    const calls = own.setProxy.mock.calls.length
    await allowFrame('https://pages.example.com/p/3')
    expect(own.setProxy.mock.calls.length).toBe(calls)

    expect(await allowFrame('http://evil.example.net/')).toBe(false)
    expect(isFramed('http://evil.example.net/')).toBe(false)
  })

  it('sends a host that the computer reaches only through its proxy to the gate, and keeps this computer out', async () => {
    routes.set('https://behind.example.org/', 'PROXY corp.example:8080; DIRECT')
    routes.set('https://cdn.jsdelivr.net/', 'PROXY corp.example:8080')
    const own = await guarded(['localhost:5173'])
    expect(lastRules(own).proxyBypassRules.split(',')).not.toContain('cdn.jsdelivr.net')
    expect(await allowFrame('https://behind.example.org/p')).toBe(true)
    const { proxyRules, proxyBypassRules } = lastRules(own)
    const bypass = proxyBypassRules.split(',')
    expect(proxyRules).toMatch(GATE)
    expect(bypass[0]).toBe('<-loopback>')
    expect(bypass).not.toContain('behind.example.org')
    expect(bypass).toContain('fonts.gstatic.com')
    expect(bypass).toContain('localhost:5173')
    // The gate opens only the artifact's own port, and never this computer.
    expect(mayTunnel('behind.example.org:443')).toBe(true)
    expect(mayTunnel('cdn.jsdelivr.net:443')).toBe(true)
    expect(mayTunnel('behind.example.org:22')).toBe(false)
    expect(mayTunnel('localhost:5173')).toBe(false)
    expect(mayTunnel('127.0.0.1:443')).toBe(false)
    routes.clear()
  })

  it('lets nothing through when the proxy rules fail to change', async () => {
    const own = await guarded()
    own.setProxy.mockImplementationOnce(() => Promise.reject(new Error('no')))
    await expect(allowFrame('https://broken.example.org/p')).rejects.toThrow('no')
    expect(isFramed('https://broken.example.org/p')).toBe(false)
    // The next try changes the rules again, and counts only once they changed.
    expect(await allowFrame('https://broken.example.org/p')).toBe(true)
    expect(isFramed('https://broken.example.org/p')).toBe(true)
  })

  it('changes the rules once for frames that open together, and keeps every origin', async () => {
    let release = () => {}
    const own = await guarded()
    const before = own.setProxy.mock.calls.length
    own.setProxy.mockImplementationOnce(() => new Promise<void>((done) => (release = done)))
    const first = allowFrame('https://one.example.org/a')
    const again = allowFrame('https://one.example.org/b')
    const other = allowFrame('https://two.example.org/a')
    expect(isFramed('https://one.example.org/a')).toBe(false)
    await vi.waitFor(() => expect(own.setProxy).toHaveBeenCalledTimes(before + 1))
    release()
    expect(await Promise.all([first, again, other])).toEqual([true, true, true])
    expect(lastRules(own).proxyBypassRules).toContain('one.example.org')
    expect(lastRules(own).proxyBypassRules).toContain('two.example.org')
    expect(own.setProxy).toHaveBeenCalledTimes(before + 2)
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

describe('the gate', () => {
  it('reads the ways in a Chromium proxy list', () => {
    expect(hopsOf('PROXY corp.example:8080; HTTPS secure.example:443;SOCKS5 s.example:1080;DIRECT')).toEqual([{ host: 'corp.example', port: 8080 }, 'direct'])
    expect(goesDirect('DIRECT')).toBe(true)
    expect(goesDirect('PROXY corp.example:8080;DIRECT')).toBe(false)
    expect(goesDirect('SOCKS5 s.example:1080')).toBe(false)
    expect(targetOf('Pages.Example.com:443')).toEqual({ host: 'pages.example.com', port: 443 })
    expect(targetOf('[::1]:80')).toEqual({ host: '[::1]', port: 80 })
    expect(targetOf('pages.example.com:0')).toBeNull()
    expect(targetOf('pages.example.com:443/x')).toBeNull()
  })

  /** A server on this computer; `serve` handles each socket. Answers its port and what each socket sent first. */
  async function server(serve: (socket: Socket, first: string) => void) {
    const firsts: string[] = []
    const listener = createServer((socket) => socket.once('data', (data) => (firsts.push(data.toString()), serve(socket, data.toString())))).listen(0, '127.0.0.1')
    await new Promise((done) => listener.once('listening', done))
    return { port: (listener.address() as { port: number }).port, firsts, close: () => listener.close() }
  }
  /** Asks the gate for a tunnel to `target`, sends `ping` through it, and answers all that came back. */
  function ask(gate: number, target: string, ping = 'ping') {
    return new Promise<string>((done) => {
      const socket = connect(gate, '127.0.0.1', () => socket.write(`CONNECT ${target} HTTP/1.1\r\nHost: ${target}\r\n\r\n`))
      let got = ''
      socket.on('data', (data) => {
        got += data.toString()
        if (got.includes('200 Connection Established\r\n\r\n') && !got.includes(ping)) socket.write(ping)
        if (got.endsWith(ping)) socket.end()
      })
      socket.on('close', () => done(got))
    })
  }

  it('tunnels an allowed host the way the computer goes there, and refuses the rest', async () => {
    const echo = await server((socket, first) => (socket.write(first), socket.pipe(socket)))
    // The corporate proxy: it answers CONNECT, then sends the tunnel to the echo server.
    const corp = await server((socket) => {
      socket.write('HTTP/1.1 200 OK\r\n\r\n')
      socket.once('data', (data) => socket.end(data))
    })
    const lists: Record<string, string> = {
      'https://behind.example.org:443/': `PROXY 127.0.0.1:${corp.port}`,
      [`https://127.0.0.1:${echo.port}/`]: 'DIRECT',
      'https://socks.example.org:443/': 'SOCKS5 127.0.0.1:1',
    }
    const allowed = new Set(['behind.example.org:443', `127.0.0.1:${echo.port}`, 'socks.example.org:443'])
    const gate = await startGate((target) => allowed.has(target), async (url) => lists[url] ?? 'DIRECT')

    expect(await ask(gate, 'behind.example.org:443')).toMatch(/200 Connection Established\r\n\r\nping$/)
    expect(corp.firsts[0]).toMatch(/^CONNECT behind\.example\.org:443 HTTP\/1\.1\r\n/)
    expect(await ask(gate, `127.0.0.1:${echo.port}`)).toMatch(/200 Connection Established\r\n\r\nping$/)
    expect(await ask(gate, 'socks.example.org:443')).toMatch(/^HTTP\/1\.1 502 /)
    expect(await ask(gate, 'other.example.org:443')).toMatch(/^HTTP\/1\.1 403 /)
    expect(await ask(gate, '192.168.1.1:443')).toMatch(/^HTTP\/1\.1 403 /)
    expect(corp.firsts).toHaveLength(1)
    // A plain request through the gate gets no answer at all, as from the proxy that is not there.
    const plain = await new Promise<string>((done) => {
      const socket = connect(gate, '127.0.0.1', () => socket.write(`GET http://127.0.0.1:${echo.port}/ HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n`))
      let got = ''
      socket.on('data', (data) => (got += data.toString()))
      socket.on('error', () => {})
      socket.on('close', () => done(got))
    })
    expect(plain).toBe('')
    expect(echo.firsts).toEqual(['ping'])
    echo.close()
    corp.close()
  })
})
