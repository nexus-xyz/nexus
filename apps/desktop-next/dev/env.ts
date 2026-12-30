import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

/**
 * The process of the real engine that works in this home, if one does. The engine outlives the app on purpose, so a
 * script stops the one it started. Its command names the home: a number that another program has by now is not it.
 */
function engineOf(home: string): number | undefined {
  try {
    const pid = Number(readFileSync(join(home, 'nexus', 'run', 'host.lock'), 'utf8'))
    // On Linux without a program of its own: after a signal, tsx leaves a script only a moment.
    const command = () => (process.platform === 'linux' ? readFileSync(`/proc/${pid}/cmdline`, 'utf8') : execFileSync('ps', ['-ww', '-o', 'command=', '-p', String(pid)], { encoding: 'utf8' }))
    if (pid > 0 && command().includes(join(home, 'nexus'))) return pid
  } catch {
    // No engine, or it is gone.
  }
  return undefined
}
function stopEngine(home: string) {
  const pid = engineOf(home)
  if (!pid) return
  try {
    process.kill(pid)
  } catch {
    // It ended by itself.
  }
}

/**
 * The environment of an Electron app that talks to a fake world. Everything it could read of the person is somewhere
 * else: home, settings, keychain and the socket of the real service.
 */
export async function fakeEnv(base: string, more: (home: string) => Promise<Record<string, string>> = async () => engine(base)): Promise<{ env: Record<string, string>; home: string; remove(): Promise<void> }> {
  // With a space, as on a Windows with a full name. `NEXUS_LONG_HOME=1`: also so long that no socket fits in it.
  const made = await mkdtemp(join(tmpdir(), 'nexus fake-'))
  const home = process.env.NEXUS_LONG_HOME ? join(made, `Ada ${'Longname '.repeat(10)}Lovelace`) : made
  await mkdir(home, { recursive: true })
  const at = async (name: string) => {
    await mkdir(join(home, name), { recursive: true, mode: 0o700 })
    return join(home, name)
  }
  // However the script ends: a step that fails, or a time limit from outside.
  const stop = () => stopEngine(home)
  const exit = () => process.exit(1)
  process.once('exit', stop).once('SIGTERM', exit).once('SIGINT', exit)
  const electron = await at('electron')
  // No global shortcut, no first run, and no question about agents that work when a script closes the app.
  await writeFile(join(electron, 'desktop.json'), JSON.stringify({ shortcut: null, keepAgents: true, onboarding: 'done' }))
  // `CLAUDE_CONFIG_DIR` and `CODEX_HOME` too: with them an engine under test writes in the person's own folders.
  const kept = Object.fromEntries(Object.entries(process.env).filter(([name, value]) => value !== undefined && !/^(NEXUS_|ELECTRON_|CLAUDE|CODEX_|ANTHROPIC_|OPENAI_)/.test(name))) as Record<string, string>
  return {
    env: {
      ...kept,
      HOME: home,
      USERPROFILE: home,
      LOCALAPPDATA: await at('local'),
      APPDATA: await at('appdata'),
      XDG_CONFIG_HOME: await at('config'),
      XDG_DATA_HOME: await at('data'),
      XDG_CACHE_HOME: await at('cache'),
      XDG_RUNTIME_DIR: await at('run'),
      NEXUS_DESKTOP_DATA_DIR: await at('nexus'),
      NEXUS_ELECTRON_USER_DATA: electron,
      NEXUS_DESKTOP_KEYCHAIN: 'file',
      // Never the person's own: connecting a plan runs it.
      NEXUS_ELECTRON_CLAUDE: resolve('dev/fake/claude.sh'),
      NEXUS_URL: base,
      NEXUS_API_KEY: 'fake',
      ...(await more(home)),
    },
    home,
    remove: async () => {
      process.off('exit', stop).off('SIGTERM', exit).off('SIGINT', exit)
      stopEngine(home)
      for (let tries = 0; engineOf(home) && tries < 50; tries++) await new Promise((done) => setTimeout(done, 100))
      await rm(made, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 })
    },
  }
}

export const engine = (base: string) => ({ NEXUS_ELECTRON_ENGINE_URL: `${base.replace('http', 'ws')}/engine` })
/** Starts the app with these settings of this computer. */
export const saved = (prefs: object) => async (home: string, base: string) => {
  await writeFile(join(home, 'electron', 'desktop.json'), JSON.stringify({ shortcut: null, keepAgents: true, onboarding: 'done', ...prefs }))
  return engine(base)
}
/** Nobody was signed in on this computer before. */
export const newcomer = async (home: string, base: string) => ({ ...(await saved({ onboarding: null })(home, base)), NEXUS_API_KEY: '' })
