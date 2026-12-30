// npm run pdf:bench dev/pdf-bench/jobs/udl.json [out.jsonl]
import { build } from 'esbuild'
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pdfWorkerCode } from '../../vite.pdfWorker'
import { bundleBench } from './bundle'
import type { Job } from './job'

const [, , input, output] = process.argv
if (!input) throw new Error('Usage: npm run pdf:bench <jobs.json> [out.jsonl]')
const { PDF_SAMPLE, PDF_CORPUS } = process.env
const manifest = PDF_CORPUS && join(PDF_CORPUS, 'manifest.json')
const jobs: Job[] = []

function add(job: Job, file?: string) {
  if (job.kind !== 'baseline' && job.kind !== 'blank' && (!file || !statSync(file, { throwIfNoEntry: false })?.isFile())) {
    console.log('skip', job.kind, job.label ?? job.path, 'missing file')
    return
  }
  const path = file ? resolve(file) : ''
  if ((job.kind === 'book' || job.kind === 'reader') && job.reopen) {
    jobs.push({ ...job, path, pass: 'cold' }, { ...job, path, pass: 'warm' })
  } else jobs.push({ ...job, path })
}

for (const job of JSON.parse(readFileSync(input, 'utf8')) as Job[]) {
  if (job.path === 'PDF_CORPUS') {
    if (!manifest || !existsSync(manifest)) {
      console.log('skip', job.kind, 'missing PDF_CORPUS/manifest.json')
      continue
    }
    const entries: { id: string; path: string }[] = JSON.parse(readFileSync(manifest, 'utf8'))
    for (const entry of entries) add({ ...job, label: entry.id }, resolve(PDF_CORPUS!, entry.path))
  } else if (job.path.startsWith('PDF_CORPUS/')) {
    add(job, PDF_CORPUS && join(PDF_CORPUS, job.path.slice('PDF_CORPUS/'.length)))
  } else add(job, job.path === 'PDF_SAMPLE' ? PDF_SAMPLE : job.path)
}

if (!jobs.length) process.exit(0)
if (!existsSync('node_modules/electron/dist')) {
  throw new Error('Missing Electron binary. Run node node_modules/electron/install.js')
}

// Separate concurrent runs and keep local paths private.
const dir = mkdtempSync(join(tmpdir(), 'pdf-bench-'))
const bundle = join(dir, 'bench.js')
const list = join(dir, 'jobs.json')
const out = output ? resolve(output) : join(dir, 'out.jsonl')
await bundleBench(dir)
// The app's build makes the same changes (vite.pdfWorker.ts).
writeFileSync(join(dir, 'pdf.worker.js'), pdfWorkerCode(readFileSync('node_modules/pdfjs-dist/build/pdf.worker.min.mjs', 'utf8')))
if (jobs.some(job => job.kind === 'reader' && job.process)) {
  const { buildFrame } = await import('./buildFrame')
  await buildFrame(join(dir, 'frame'))
}
if (jobs.some(job => job.kind === 'park')) {
  await build({ entryPoints: ['dev/pdf-bench/park.ts'], bundle: true, platform: 'node', external: ['electron'], outfile: join(dir, 'park.cjs') })
}
// An experiment takes one thing away without a change of the app: [{ "file", "from", "to" }] on what was built.
if (process.env.PDF_BENCH_PATCH) {
  for (const { file, from, to } of JSON.parse(readFileSync(process.env.PDF_BENCH_PATCH, 'utf8')) as { file: string; from: string; to: string }[]) {
    const code = readFileSync(join(dir, file), 'utf8')
    if (!code.includes(from)) throw new Error('Nothing to change in ' + file + ': ' + from)
    writeFileSync(join(dir, file), code.replaceAll(from, () => to))
  }
}
writeFileSync(list, JSON.stringify(jobs))
console.log('Results', out)
// The kernel's numbers for each process, read by a small program of the bench's own.
let footprints = ''
if (process.platform === 'darwin') {
  footprints = join(dir, 'footprints')
  if (spawnSync('cc', ['-O2', '-o', footprints, 'dev/pdf-bench/footprints.c'], { stdio: 'inherit' }).status) footprints = ''
}
const child = spawnSync('node_modules/.bin/electron', ['dev/pdf-bench/main.cjs', list, out], {
  env: { ...process.env, PDF_BENCH_JS: bundle, PDF_BENCH_FOOTPRINTS: footprints },
  stdio: 'inherit',
})
if (child.error) throw child.error
process.exitCode = child.status ?? 1
