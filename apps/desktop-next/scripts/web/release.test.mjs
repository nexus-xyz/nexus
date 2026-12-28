import assert from 'node:assert/strict'
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { digest, site } from './files.mjs'
import { move, release } from './release.mjs'
import { current, upload } from './vercel.mjs'

const sha = 'a'.repeat(40)
const files = {
  'boot.js': 'start', 'forget.js': 'end', 'THIRD_PARTY_NOTICES.txt': 'terms',
  'assets/a-12345678.js': 'part',
}

test('allow only the complete static build, without maps or hidden files', t => {
  const root = mkdtempSync(join(tmpdir(), 'site-'))
  t.after(() => rmSync(root, { recursive: true }))
  mkdirSync(join(root, 'assets'))
  for (const [file, text] of Object.entries(files)) writeFileSync(join(root, file), text)
  assert.equal(site(root, sha).get('build.txt').toString(), sha)
  for (const name of ['.env', 'assets/a-12345678.js.map', 'build.txt', 'files.json']) {
    writeFileSync(join(root, name), 'bad')
    assert.throws(() => site(root, sha))
    rmSync(join(root, name))
  }
  writeFileSync(join(root, 'boot.js'), '//# sourceMappingURL=inline')
  assert.throws(() => site(root, sha))
  rmSync(join(root, 'boot.js'))
  assert.throws(() => site(root, sha))
})

function fake() {
  const state = { dev: { id: 'new', sha }, live: { id: 'old' } }
  const calls = []
  return {
    dev: 'dev', live: 'live', previous: 'previous', state, calls,
    saved: () => state.previous,
    current: name => state[name],
    assign(name, build) { calls.push(name); state[name] = build },
    verify(name, build) { assert.equal(state[name], build); calls.push('read ' + name) },
  }
}

test('only the exact dev build goes live, and back uses the saved deployment', async () => {
  const service = fake()
  await assert.rejects(release('release', 'b'.repeat(40), service))
  assert.deepEqual(service.calls, [])
  await release('release', sha, service)
  assert.deepEqual(service.calls, ['read dev', 'previous', 'read previous', 'live', 'read live'])
  assert.equal(service.state.live, service.state.dev)
  await release('back', '', service)
  assert.equal(service.state.live.id, 'old')
})

test('a failed promotion preserves the previous rollback', async () => {
  const service = fake()
  service.state.previous = { id: 'older' }
  const verify = service.verify
  service.verify = (host, build) => {
    if (host === 'live' && build.id === 'new') throw new Error('bad files')
    verify(host, build)
  }
  await assert.rejects(release('release', sha, service), /bad files/)
  assert.equal(service.state.live.id, 'old')
  assert.equal(service.state.previous.id, 'older')
})

for (const name of ['live', 'dev']) {
  test(`restore and check ${name} after a bad public read or a lost response`, async () => {
    for (const fault of ['verify', 'assign']) {
      const service = fake()
      const before = service.state[name]
      const perform = service[fault]
      service[fault] = (host, build) => {
        perform(host, build)
        if (build !== before) throw new Error('failed')
      }
      await assert.rejects(move(name, before, { id: 'bad' }, service), /failed/)
      assert.equal(service.state[name], before)
      assert.equal(service.calls.at(-1), 'read ' + name)
    }
  })
}

test('upload keeps the previous imports, checks the remote list and reads every public byte', async t => {
  const old = 'assets/b-12345678.js'
  const bytes = new Map([[digest('old'), Buffer.from('old')]])
  const reads = new Set()
  let deployment
  const json = Response.json.bind(Response)
  t.mock.method(globalThis, 'fetch', async (url, options) => {
    const { hostname, pathname } = new URL(url)
    if (hostname !== 'api.vercel.com') {
      assert(!options.headers)
      const name = pathname.slice(1)
      reads.add(name)
      return new Response(name === old ? 'old' : bytes.get(deployment.files.find(f => f.file === name).sha))
    }
    if (pathname.startsWith('/v9/projects/')) return json({ id: 'project' })
    if (pathname === '/v2/files') {
      assert.equal(options.headers['x-vercel-digest'], digest(options.body))
      bytes.set(digest(options.body), options.body)
      return new Response()
    }
    if (pathname === '/v13/deployments') {
      deployment = JSON.parse(options.body)
      assert(!deployment.target)
      return json({ id: 'dpl_test' })
    }
    if (pathname === '/v13/deployments/dpl_test') {
      return json({ ...deployment, readyState: 'READY', url: 'example.org' })
    }
    if (pathname.startsWith('/v4/aliases/')) return json({ deploymentId: 'dpl_test' })
    assert.equal(pathname, '/v6/deployments/dpl_test/files')
    const tree = deployment.files.map(({ file, sha }) => ({ type: 'file', name: file.split('/').at(-1), uid: sha }))
    // As Vercel lists them: under one folder that no address has.
    return json([{ name: 'src', type: 'directory', children: [...tree.filter(f => !f.name.includes('-')), {
      name: 'assets', type: 'directory', children: tree.filter(f => f.name.includes('-')),
    }] }])
  })
  const build = new Map(Object.entries({ ...files, 'build.txt': sha }).map(([k, v]) => [k, Buffer.from(v)]))
  const prior = { active: [old], files: new Map([[old, digest('old')]]) }
  const target = await upload(build, sha, [['example.org', prior]])
  assert.deepEqual(reads, new Set(build.keys()))
  assert.deepEqual(target.active, ['assets/a-12345678.js'])
  assert(target.files.has(old))
  deployment.files.push({ file: 'extra', sha: digest('extra') })
  await assert.rejects(current('example.org'), /Unexpected site file/)
})
