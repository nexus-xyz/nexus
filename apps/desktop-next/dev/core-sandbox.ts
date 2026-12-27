import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'

// The agent sandbox of the real engine (nexus #2989), with the app's own folders closed to it: `npm run build`, then
//   NEXUS_HOST_BINARY=<nexus-host> NEXUS_FAKE_CLAUDE=<fake-claude> npx tsx dev/core-sandbox.ts
// Off, an agent runs as before. On, it either runs and cannot read the sign-in, or, on a computer that lets nobody make
// a sandbox, it never starts and the session says so. The agent here is a script that writes down what it could read.
const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
for (const binary of [host, agent]) if (!existsSync(binary)) throw new Error(`There is no ${binary}.`)
needScreen()
const fake = await startFake()

async function run(sandbox: 'off' | 'on') {
  const { app, page, home, close } = await launch(fake.at('empty'), '/', async (home) => {
    const own = join(home, 'config', 'xyz.nexus.desktop-electron')
    await mkdir(own, { recursive: true })
    await writeFile(join(own, 'vault.json'), JSON.stringify({ 'https://nobody.test': 'KEPT-OUT' }), { mode: 0o600 })
    // The values of the person's MCP servers, that the engine keeps beside its settings.
    await mkdir(join(own, 'engine'))
    await writeFile(join(own, 'engine', 'vault.json'), JSON.stringify({ nobody: 'KEPT-VALUE' }), { mode: 0o600 })
    await writeFile(join(home, 'electron', 'cookies-here'), 'KEPT-OUT')
    await mkdir(join(home, 'bin'))
    const saw = join(home, 'bakery', '.git', 'saw')
    await writeFile(
      join(home, 'bin', 'claude'),
      `#!/bin/sh\n[ -d '${dirname(saw)}' ] && { echo ran; cat '${join(own, 'vault.json')}' '${join(own, 'engine', 'vault.json')}' '${join(home, 'electron', 'cookies-here')}' 2>/dev/null; } >> '${saw}'\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`,
      { mode: 0o755 },
    )
    return { NEXUS_HOST_BINARY: host, NEXUS_DESKTOP_AGENT_SANDBOX: sandbox, PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
  })
  try {
    const project = join(home, 'bakery')
    await mkdir(project)
    await writeFile(join(project, 'README.md'), '# Bakery\n')
    const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
    git('init', '-b', 'main')
    git('add', '.')
    git('commit', '-m', 'First')
    await app.evaluate(({ dialog }, folder) => void (dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })), project)
    page.setDefaultTimeout(60_000)
    await page.getByText('What should we build?').waitFor()
    const pid = (await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8')).trim()
    const args = (await readFile(`/proc/${pid}/cmdline`, 'utf8')).split('\0')
    const closed = args.flatMap((arg, at) => (arg === '--close' ? [args[at + 1]] : []))
    assert.deepEqual(closed, [join(home, 'config', 'xyz.nexus.desktop-electron'), join(home, 'electron')])
    const settings = args[args.indexOf('--settings') + 1]
    assert.ok(settings?.startsWith(`${closed[0]}/engine/`), `the settings are in ${settings}`)

    await page.getByRole('button', { name: 'Open a folder' }).click()
    await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
    const box = page.locator('main textarea:not([inert] *)')
    await box.fill('hello')
    await box.press('Enter')
    const worked = page.getByText(/^Worked for/).first()
    const refused = page.getByText("The agent didn't start because its sandbox couldn't be set up").first()
    await worked.or(refused).first().waitFor()
    const saw = await readFile(join(project, '.git', 'saw'), 'utf8').catch(() => '')
    await page.screenshot({ path: `out/sandbox-${sandbox}.png` })
    if (sandbox === 'off') {
      assert.ok(await worked.isVisible(), 'An agent does not run with the sandbox off.')
      assert.match(saw, /KEPT-OUT[^]*KEPT-VALUE/, 'The script does not read what it should: this check proves nothing.')
    } else {
      assert.doesNotMatch(saw, /KEPT-/, 'The agent read what is closed to it.')
      if (await refused.isVisible()) assert.equal(saw, '', 'An agent ran without its sandbox.')
      else assert.match(saw, /ran/)
    }
    console.log(`✓ sandbox ${sandbox}: ${sandbox === 'off' ? 'the agent runs' : saw ? 'the agent runs, and cannot read the sign-in, the MCP values or the cookies' : 'no sandbox here, so no agent ran, and the session says so'}`)
  } catch (error) {
    await page.screenshot({ path: `out/sandbox-${sandbox}-failed.png` })
    console.error(await readFile(join(home, 'nexus', 'service.log'), 'utf8').then((text) => text.slice(-2000), () => 'no log'))
    throw error
  } finally {
    await close()
  }
}

let ok = true
for (const sandbox of ['off', 'on'] as const) await run(sandbox).catch((error: unknown) => ((ok = false), console.error(`✗ sandbox ${sandbox}:`, error)))
await fake.close()
process.exit(ok ? 0 : 1)
