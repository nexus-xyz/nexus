import assert from 'node:assert/strict'
import { setTimeout as sleep } from 'node:timers/promises'
import { asset, check, digest } from './files.mjs'

const project = 'nexus-app-web'
export const dev = process.env.WEB_DEV_HOST
export const live = process.env.WEB_LIVE_HOST
export const previous = process.env.WEB_PREVIOUS_HOST

export function checkHosts() {
  const hosts = [dev, live, previous]
  for (const host of hosts) assert.match(host, /^[a-z0-9-]+\.vercel\.app$/, 'Set the three web host variables')
  assert.equal(new Set(hosts).size, 3, 'Web addresses must differ')
}

async function api(path, body, sha) {
  const headers = { authorization: `Bearer ${process.env.VERCEL_TOKEN}` }
  if (sha) headers['x-vercel-digest'] = sha
  if (body) headers['content-type'] = sha ? 'application/octet-stream' : 'application/json'
  const response = await fetch('https://api.vercel.com' + path, {
    method: body ? 'POST' : 'GET', headers, redirect: 'error', signal: AbortSignal.timeout(30000),
    body: sha ? body : JSON.stringify(body),
  })
  if (!response.ok) throw Object.assign(new Error(`Vercel ${path} returned ${response.status}`), { status: response.status })
  if (!sha) return response.json()
}

async function each(items, visit) {
  const work = items[Symbol.iterator]()
  let failure
  await Promise.all(Array.from({ length: 12 }, async () => {
    for (const item of work) {
      if (failure) return
      try { await visit(item) } catch (error) { failure = error }
    }
  }))
  if (failure) throw failure
}

async function read(host, path, sha) {
  const response = await fetch(`https://${host}/${path}`, { redirect: 'error', signal: AbortSignal.timeout(15000) })
  assert.equal(response.status, 200, `Cannot read ${host}/${path}`)
  const bytes = Buffer.from(await response.arrayBuffer())
  assert.equal(digest(bytes), sha, `Wrong bytes at ${host}/${path}`)
  return bytes
}

function flatten(tree, prefix = '', files = new Map()) {
  for (const { type, name, uid, children } of tree) {
    assert(!name.includes('/'))
    if (type === 'directory') flatten(children, prefix + name + '/', files)
    else {
      assert.equal(type, 'file')
      assert.match(uid, /^[a-f0-9]{40}$/)
      files.set(prefix + name, uid)
    }
  }
  return files
}

async function snapshot(id) {
  assert.match(id, /^dpl_[a-zA-Z0-9]+$/)
  const { name, readyState, meta, url } = await api('/v13/deployments/' + id)
  assert.equal(name, project)
  assert.equal(readyState, 'READY')
  const tree = await api(`/v6/deployments/${id}/files`)
  // Vercel lists what was uploaded under one folder, src, which is in no address.
  const files = flatten(tree.length === 1 && tree[0].name === 'src' ? tree[0].children : tree)
  const sha = meta?.webCommit
  check([...files.keys()], !sha)
  if (sha) {
    assert.match(sha, /^[a-f0-9]{40}$/)
    assert.equal(files.get('build.txt'), digest(sha))
  } else assert(!files.has('build.txt'))
  // One bit per sorted filename distinguishes this build's files from those kept for old tabs.
  const bits = Buffer.from(meta?.webActive ?? '', 'base64')
  if (sha) assert.equal(bits.length, Math.ceil(files.size / 8))
  const active = [...files.keys()].sort().filter((file, i) => asset.test(file) && (!sha || bits[i >> 3] & (1 << (i % 8))))
  return { id, files, active, sha, url }
}

const at = async host => (await api('/v4/aliases/' + host)).deploymentId
export const current = async host => snapshot(await at(host))
export async function saved() {
  let id
  try { id = await at(previous) } catch (error) {
    if (error.status === 404) return
    throw error
  }
  return snapshot(id)
}
export const assign = (host, target) => api(`/v2/deployments/${target.id}/aliases`, { alias: host })

export async function verify(host, target) {
  for (let attempt = 0; ; attempt++) {
    try {
      if (host !== target.url) assert.equal(await at(host), target.id)
      await read(host, 'boot.js', target.files.get('boot.js'))
      await each(target.files, ([file, sha]) => read(host, file, sha))
      console.log(`${host} serves ${target.sha ?? target.id}, ${target.files.size} files match`)
      return
    } catch (error) {
      if (attempt === 3) throw error
      await sleep(10000)
    }
  }
}

export async function upload(files, sha, sources) {
  const active = new Set(files.keys())
  const known = new Set(sources.flatMap(([, old]) => [...old.files.values()]))
  for (const [host, old] of sources) {
    await each(old.active, async name => {
      const expected = old.files.get(name)
      if (files.has(name)) assert.equal(digest(files.get(name)), expected)
      else files.set(name, await read(host, name, expected))
    })
  }
  const bits = Buffer.alloc(Math.ceil(files.size / 8))
  const list = [...files.keys()].sort().map((file, i) => {
    if (active.has(file)) bits[i >> 3] |= 1 << (i % 8)
    const bytes = files.get(file)
    return { file, sha: digest(bytes), size: bytes.length }
  })
  // No production target. Only an explicit alias request may change an address.
  const { id: projectId } = await api('/v9/projects/' + project)
  await each(list.filter(item => !known.has(item.sha)), item => api('/v2/files', files.get(item.file), item.sha))
  const { id } = await api('/v13/deployments', {
    name: project, project: projectId, files: list, meta: { webCommit: sha, webActive: bits.toString('base64') },
  })
  for (let n = 0; n < 60; n++) {
    const { readyState } = await api('/v13/deployments/' + id)
    if (readyState === 'READY') break
    assert(!['ERROR', 'CANCELED'].includes(readyState), 'Upload failed')
    await sleep(5000)
  }
  const target = await snapshot(id)
  assert.equal(target.sha, sha)
  assert.deepEqual(target.active, [...active].filter(name => asset.test(name)).sort())
  assert.deepEqual(target.files, new Map(list.map(item => [item.file, item.sha])))
  await verify(target.url, target)
  return target
}
