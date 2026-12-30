import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'

// Run after a default desktop build, with the same engine and fake agent as core:check.
needScreen()
const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
const fake = await startFake()
const desktop = await launch(fake.at('empty'), '/', async (home) => {
  const bin = join(home, 'bin')
  await mkdir(bin)
  // The engine can pass several MCP configurations. Keep only their server names.
  await writeFile(join(bin, 'servers.cjs'), `
    const servers = process.argv.filter(arg => arg.startsWith('--mcp-config='))
      .flatMap(arg => Object.keys(JSON.parse(arg.slice('--mcp-config='.length)).mcpServers))
    if (servers.length) require('node:fs').writeFileSync(require('node:path').join(process.env.HOME, 'servers.json'), JSON.stringify(servers))
  `)
  await writeFile(join(bin, 'claude'), `#!/bin/sh
'${process.execPath}' '${join(bin, 'servers.cjs')}' "$@"
exec '${agent}' "$@"
`, { mode: 0o755 })
  const PATH = `${bin}:/usr/bin:/bin`
  for (const profile of ['.zprofile', '.zshrc', '.bash_profile']) await writeFile(join(home, profile), `export PATH='${PATH}'\n`)
  return { NEXUS_HOST_BINARY: host, NEXUS_DESKTOP_VIDEO: '1', PATH }
})
const { page, app, home } = desktop
try {
  const project = join(home, 'films')
  await mkdir(project)
  const git = (...args: string[]) => execFileSync('git', args, { cwd: project, env: { ...process.env, HOME: home } })
  git('init', '-b', 'main')
  git('-c', 'user.name=Test', '-c', 'user.email=test.invalid', 'commit', '--allow-empty', '-m', 'First')
  await app.evaluate(({ dialog }, folder) => {
    dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
  }, project)
  await page.getByRole('button', { name: 'Open a folder' }).click()
  await page.getByRole('main').getByRole('button', { name: 'films' }).waitFor()
  const box = page.locator('main textarea:not([inert] *)')
  await box.fill('hello')
  await box.press('Enter')
  await page.getByText(/^Worked for/).waitFor({ timeout: 45_000 })
  const servers: string[] = JSON.parse(await readFile(join(home, 'servers.json'), 'utf8'))
  assert.ok(servers.includes('nexus_browser'))
  assert.ok(!servers.includes('nexus_video'))
  const pane = page.getByRole('complementary', { name: 'Session tools' })
  if (!(await pane.count())) await page.getByRole('button', { name: 'Show the side pane' }).click()
  await pane.getByRole('tab', { name: /^Changes/ }).waitFor()
  assert.equal(await pane.getByRole('tab', { name: /^Video/ }).count(), 0)
  await pane.getByRole('button', { name: 'Add a tool or a terminal' }).click()
  await page.getByRole('menuitem', { name: /^Browser/ }).waitFor()
  assert.equal(await page.getByRole('menuitem', { name: /^Video/ }).count(), 0)
  await page.keyboard.press('Escape')
  await page.keyboard.press('ControlOrMeta+k')
  await page.getByRole('dialog').getByRole('combobox').fill('show')
  await page.getByRole('option', { name: /Show changes/ }).waitFor()
  assert.equal(await page.getByRole('option', { name: /Show Video/ }).count(), 0)
  // Only a standard scheme gives a film its own origin in Chromium.
  assert.equal(await page.evaluate(() => new URL('film://check/').origin), 'null')
  assert.equal(await app.evaluate(({ app }) => app.getAppMetrics().some((p) => p.name === 'Video')), false)
  console.log('No Video tab, command, film origin, worker or agent server.')
} finally {
  await desktop.close()
  await fake.close()
}
