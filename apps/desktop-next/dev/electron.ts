import { spawn } from 'node:child_process'
import { statSync } from 'node:fs'
import electron from 'electron'
import { fakeEnv } from './env'
import { startFake } from './fake/server'

// `npm run dev:fake [world]`: the real Electron app with hot reload, against the fake. It reads nothing of yours.
// `npm run try -- --demo` runs the same with `--built [Electron's flags]`: the built app, as fast as it really is, and
// with Chromium's sandbox.

const at = process.argv.indexOf('--built')
const built = at > 0 ? process.argv.slice(at + 1) : undefined
const world = process.argv[2] && at !== 2 ? process.argv[2] : 'default'
const fake = await startFake()
const { env, remove } = await fakeEnv(fake.at(world, 'dev'))
// A Linux where npm could not set up Chromium's sandbox helper, and that lets no program make its own. Only here: the
// data is made up, and the packaged app never goes without its sandbox.
const helper = process.platform === 'linux' ? statSync('node_modules/electron/dist/chrome-sandbox', { throwIfNoEntry: false }) : undefined
const bare = helper && !(helper.uid === 0 && helper.mode & 0o4000)
const app = built
  ? spawn(electron as unknown as string, [...built, '.'], { stdio: 'inherit', env })
  : spawn(process.execPath, ['node_modules/electron-vite/bin/electron-vite.js', 'dev', ...(bare ? ['--noSandbox'] : [])], { stdio: 'inherit', env })
process.on('SIGINT', () => app.kill('SIGINT')).on('SIGTERM', () => app.kill('SIGTERM'))
app.on('close', async (code) => {
  await Promise.all([fake.close(), remove()])
  process.exit(code ?? 0)
})
