import { strict as assert } from 'node:assert'
import { existsSync, readFileSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { join, resolve } from 'node:path'
import type { Auth } from '../src/host/auth'
import { fakeEnv } from './env'

// `npm run secrets:check`: the real engine, started as the app starts it, in a home of its own and with no window. The
// app's sign-in and the values of the person's MCP servers are on the same computer. The engine must never find the
// first by itself, and neither side may undo what the other saved. `NEXUS_HOST_BINARY` as in dev/core-check.ts.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
if (!existsSync(host)) throw new Error(`There is no ${host}. Set NEXUS_HOST_BINARY.`)

/** A made-up Gateway that only writes down who asks. */
const asked: string[] = []
const server = createServer((request, answer) => {
  asked.push(`${request.url} ${request.headers.authorization ?? ''}`)
  answer.writeHead(404).end('{}')
})
await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
const gateway = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
const TOKEN = 'made-up-sign-in'

const { env, home, remove } = await fakeEnv(gateway, () => Promise.resolve({}))
delete env.NEXUS_API_KEY
for (const name of Object.keys(process.env)) if (!(name in env)) delete process.env[name]
Object.assign(process.env, env)

const { configDir } = await import('../src/host/paths')
const { settingsPath } = await import('../src/host/settings')
const { deleteToken, getToken, setToken } = await import('../src/host/tokens')
const { LocalService } = await import('../src/host/local')

const ours = join(configDir(), 'vault.json')
const theirs = join(settingsPath(), '..', 'vault.json')
const read = (path: string) => JSON.parse(readFileSync(path, 'utf8')) as Record<string, string>
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
const enginePid = () => Number(readFileSync(join(home, 'nexus', 'run', 'host.lock'), 'utf8'))
let signIn: { gateway: string; token: string; org: string } | null = null
const auth = { engineSignIn: () => signIn, goesWithout: true } as unknown as Auth
const start = async () => {
  const local = new LocalService(auth, host, { version: '0.0.0', packaged: false })
  await local.start()
  for (let tries = 0; local.view.state !== 'ready'; tries++) {
    assert.ok(tries < 300, `the engine is ${JSON.stringify(local.view)}`)
    await wait(100)
  }
  return local
}
const change = (local: InstanceType<typeof LocalService>, name: string, value: string) =>
  local.ask('changeMcpServer', {
    change: { kind: 'add', server: { name, runs: { kind: 'url', url: 'https://127.0.0.1:9/mcp' }, secrets: [{ name: 'Authorization', value }] } },
    idempotencyKey: `add-${name}`,
  })

let local: InstanceType<typeof LocalService> | undefined
const steps: Record<string, () => Promise<void>> = {
  'with our sign-in saved and not given to it, the engine stays signed out': async () => {
    await mkdir(join(settingsPath(), '..'), { recursive: true })
    // Both the names it could look for are there: the server, and the sign-in for it.
    await writeFile(settingsPath(), JSON.stringify({ gatewayUrl: gateway, org: 'acme' }))
    await setToken(gateway, TOKEN)
    assert.deepEqual(read(ours), { [gateway]: TOKEN })
    local = await start()
    // Longer than its own first try to sign in (5 s).
    await wait(6_000)
    assert.deepEqual(asked, [])
  },
  'values saved while the person signs in and out: both sides are right': async () => {
    const names = Array.from({ length: 12 }, (_, at) => `server-${at}`)
    await Promise.all([
      ...names.map((name) => change(local!, name, `value of ${name}`)),
      (async () => {
        for (let round = 0; round < 40; round++) {
          await (round % 2 ? setToken(gateway, TOKEN) : deleteToken(gateway))
          await wait(5)
        }
        await deleteToken(gateway)
      })(),
    ])
    assert.deepEqual(read(ours), {}, 'the sign-out was undone')
    assert.equal(await getToken(gateway), null)
    const kept = JSON.stringify(read(theirs))
    for (const name of names) assert.ok(kept.includes(`value of ${name}`), `${name} lost its value`)
    assert.ok(!kept.includes(TOKEN))
    const { servers } = await local!.ask('listMcpServers', {})
    assert.equal(servers.filter(({ problem }) => !problem).length, names.length, JSON.stringify(servers))
  },
  'a sign-in that is given to it does reach Gateway, so the first step would have seen one': async () => {
    signIn = { gateway, token: TOKEN, org: 'acme' }
    const second = await start()
    for (let tries = 0; !asked.some((one) => one.includes(TOKEN)); tries++) {
      assert.ok(tries < 200, `the engine asked ${asked.join(', ') || 'nothing'}`)
      await wait(100)
    }
    second.stop()
  },
}

let failed = false
for (const [name, step] of Object.entries(steps)) {
  try {
    await step()
    console.log(`✓ ${name}`)
  } catch (error) {
    failed = true
    console.error(`✗ ${name}\n${(error as Error).stack}`)
    break
  }
}
if (failed) console.error(existsSync(join(home, 'nexus', 'service.log')) ? readFileSync(join(home, 'nexus', 'service.log'), 'utf8').slice(-1500) : 'no log')
local?.stop()
try {
  process.kill(enginePid())
} catch {}
await wait(800)
await remove()
server.close()
process.exit(failed ? 1 : 0)
