import assert from 'node:assert/strict'
import { appendFileSync } from 'node:fs'
import { site } from './files.mjs'
import * as host from './vercel.mjs'

export async function move(address, before, after, service = host) {
  const { assign, verify } = service
  try {
    await assign(address, after)
    await verify(address, after)
  } catch (error) {
    // A timeout can mean Vercel accepted the move but the reply was lost.
    console.error(`Restoring ${before.id} at ${address}`)
    await assign(address, before)
    await verify(address, before)
    throw error
  }
}

export async function release(action, sha, service = host) {
  const { dev, live, previous, current, assign, verify, upload } = service
  const address = action === 'dev' ? dev : live
  const before = await current(address)
  let after
  if (action === 'dev') {
    after = await upload(site('out/site', sha), sha, [[dev, before], [live, await current(live)]])
  } else if (action === 'release') {
    after = await current(dev)
    assert.match(sha, /^[a-f0-9]{40}$/)
    assert.equal(after.sha, sha, 'Dev does not have this commit')
    await verify(dev, after)
  } else {
    assert.equal(action, 'back')
    after = await current(previous)
    await verify(previous, after)
  }
  if (before.id === after.id) return console.log('Already there')
  const note = `${address}: ${before.id} to ${after.id} (${after.sha ?? 'older build'})\n`
  console.log(note)
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, note)
  if (action !== 'release') return move(address, before, after, service)
  const saved = await service.saved()
  try {
    // Keep an address on the previous deployment so that retention cannot remove it.
    await assign(previous, before)
    await verify(previous, before)
    await move(address, before, after, service)
  } catch (error) {
    // Preserve the last working rollback if production never changed or was restored.
    if (saved && (await current(live)).id === before.id) {
      await assign(previous, saved)
      await verify(previous, saved)
    }
    throw error
  }
}

if (import.meta.main) {
  assert.equal(process.env.GITHUB_REF, 'refs/heads/main')
  if (!process.env.VERCEL_TOKEN) console.log('DESKTOP_NEXT_WEB_TOKEN is missing. Skipping upload and all address changes.')
  else {
    host.checkHosts()
    await release(process.env.ACTION, process.env.COMMIT)
  }
}
