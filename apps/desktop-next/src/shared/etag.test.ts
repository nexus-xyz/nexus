import { afterEach, describe, expect, it, vi } from 'vitest'
import { Gateway } from './gateway'

const gateway = () => new Gateway({ base: 'http://g', token: null, client: 't' })

/** A Gateway whose settings version moves with each edit. */
function server() {
  let version = 1
  const sent: string[] = []
  vi.stubGlobal('fetch', async (_url: string, init: { method: string; headers: Record<string, string> }) => {
    const match = init.headers['if-match']
    sent.push(`${init.method}${match ? ` ${match}` : ''}`)
    if (init.method === 'GET') return new Response('{}', { headers: { etag: `"${version}"` } })
    if (match !== `"${version}"`) return new Response('{"error":{"code":"version_mismatch"}}', { status: match ? 412 : 428 })
    version++
    return new Response('{}')
  })
  return { sent, elsewhere: () => void version++ }
}

describe('an edit of an editable resource', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('carries the version last read, reading first when it has none', async () => {
    const { sent } = server()
    const g = gateway()
    await g.put('/v1/orgs/settings', {})
    await g.put('/v1/orgs/settings', {})
    expect(sent).toEqual(['GET', 'PUT "1"', 'GET', 'PUT "2"'])
  })

  it('is refused over a change made elsewhere, and works on the next try', async () => {
    const { elsewhere } = server()
    const g = gateway()
    await g.get('/v1/orgs/settings')
    elsewhere()
    await expect(g.put('/v1/orgs/settings', {})).rejects.toMatchObject({ status: 412 })
    await g.put('/v1/orgs/settings', {})
  })

  it('leaves other writes alone', async () => {
    const { sent } = server()
    await gateway().post('/v1/teams', {}).catch(() => {})
    expect(sent).toEqual(['POST'])
  })
})
