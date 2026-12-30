import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'

// The addresses that the agent service really has, copied by hand. The fake answers whatever we wrote in it, so without this list a wrong address passes every other test.
const SERVICE = [
  'POST /agent/ask',
  'GET /agent/conversations',
  'GET /agent/conversations/*',
  'DELETE /agent/conversations/*',
  'POST /agent/conversations/*/read',
  'POST /agent/conversations/*/archive',
  'POST /agent/conversations/*/compact',
  'GET /agent/memory',
  'DELETE /agent/memory',
  'POST /agent/memory/notes',
  'PATCH /agent/memory/notes/*',
  'DELETE /agent/memory/notes/*',
  'PUT /agent/memory/learning',
  'POST /agent/memory/import',
  'DELETE /agent/memory/imports/*',
  'GET /agent/approvals/settings',
  'PUT /agent/approvals/settings',
  'DELETE /agent/approvals/rules',
  'DELETE /agent/approvals/rules/*',
  'GET /agent/watches',
  'POST /agent/watches',
  'GET /agent/watches/*',
  'PATCH /agent/watches/*',
  'DELETE /agent/watches/*',
  'GET /agent/brief/today',
  'GET /agent/model',
  'PUT /agent/model',
  'GET /agent/runs-on',
  'PUT /agent/runs-on',
  'GET /agent/context',
  'GET /agent/compaction',
  'PUT /agent/compaction',
  'GET /agent/pause',
  'PUT /agent/pause',
  'GET /agent/privacy',
  'POST /agent/revoke',
  'PATCH /agent/writes/*',
  'POST /agent/writes/*/approve',
  'POST /agent/writes/*/decline',
  'GET /agent/vault',
  'GET /agent/vault/activity',
  'PUT /agent/vault/logins/*',
  'PUT /agent/vault/card',
  'POST /agent/vault/asks/*/approve',
  'POST /agent/vault/asks/*/decline',
  'GET /agent/intro',
  'GET /agent/routines',
  'POST /agent/routines',
  'GET /agent/routines/*',
  'DELETE /agent/routines/*',
  'POST /agent/intro/seen',
]

const file = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8')
const plain = (path: string) => path.replace(/^\/v1/, '').replace(/\?.*$/, '')
/** The `METHOD, path` pairs of the calls in a file, each part that is filled in as `*`. */
const asked = (source: string) =>
  [...source.matchAll(/\('(GET|POST|PUT|PATCH|DELETE)', (?:'(\/agent[^']*)'|`(\/agent.*?)`(?=[,)]))/g)].flatMap(([, method, whole, filled]) => {
    // Rules are forgotten one or all: `rules${id ? `/${id}` : ''}`.
    if (filled?.includes('${id ? ')) return [`${method} ${filled.replace(/\$\{.*$/, '')}`, `${method} ${filled.replace(/\$\{.*$/, '/*')}`]
    const path = whole ?? filled!.replace('${yes ? \'approve\' : \'decline\'}', 'approve').replace(/\$\{[^}]*\}/g, '*')
    return [`${method} ${plain(path)}`]
  })

describe('the addresses', () => {
  it.each(['./settings.ts', './server.ts'])('%s asks only for what the service has', (path) => {
    const found = asked(file(path))
    expect(found.length).toBeGreaterThan(5)
    expect(found.filter((one) => !SERVICE.includes(one))).toEqual([])
  })
  it('the fake has no address of its own', () => {
    const found = [...file('../../../dev/fake/routes/nexus.ts').matchAll(/^ {2}'([A-Z]+) \/v1(\/agent\/[^']*)'/gm)].map(([, method, path]) => `${method} ${path!.replace(/:\w+/g, '*')}`)
    expect(found.length).toBeGreaterThan(20)
    expect(found.filter((one) => !SERVICE.includes(one))).toEqual([])
  })
})
