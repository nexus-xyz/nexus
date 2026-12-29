// Prepare an editable sample in the test cache. Never install into the app.
import { execFileSync } from 'node:child_process'
import { cpSync, mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { createRequire } from 'node:module'

const folder = resolve(process.argv[2] || join(tmpdir(), 'film-fixture'))
mkdirSync(folder, { recursive: true })
for (const name of ['package.json', 'src', 'public']) {
  cpSync(join(import.meta.dirname, name), join(folder, name), { recursive: true })
}
const require = createRequire(import.meta.url)
cpSync(require.resolve('katex/dist/fonts/KaTeX_Typewriter-Regular.woff2'), join(folder, 'public/type.woff2'))

// A short decaying pulse gives a seek and a mute test an audible edge.
const wav = Buffer.alloc(44 + 8000)
wav.write('RIFF')
wav.writeUInt32LE(wav.length - 8, 4)
wav.write('WAVEfmt ', 8)
wav.writeUInt32LE(16, 16)
wav.writeUInt16LE(1, 20)
wav.writeUInt16LE(1, 22)
wav.writeUInt32LE(8000, 24)
wav.writeUInt32LE(16000, 28)
wav.writeUInt16LE(2, 32)
wav.writeUInt16LE(16, 34)
wav.write('data', 36)
wav.writeUInt32LE(wav.length - 44, 40)
for (let i = 0; i < 4000; i++) wav.writeInt16LE(Math.round(6000 * Math.sin(i * 0.41) * Math.exp(-i / 600)), 44 + i * 2)
writeFileSync(join(folder, 'public/pulse.wav'), wav)

execFileSync(process.platform === 'win32' ? 'npm.cmd' : 'npm', ['install', '--no-audit', '--no-fund', '--prefer-offline', '--cache', join(folder, '.npm')], { cwd: folder, stdio: 'inherit' })
console.log(folder)
