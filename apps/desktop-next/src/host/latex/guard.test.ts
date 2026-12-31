import { spawnSync } from 'node:child_process'
import { access, cp, mkdir, mkdtemp, readFile, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { guardOf } from './guard'
import { packagesOf } from './packages'
import { compile, run } from './run'

test('requires trust without confinement', async () => {
  expect((await guardOf('linux')).needs).toBe('trust')
  expect((await guardOf('win32')).needs).toBe('trust')
})

const confined = test.skipIf(process.platform !== 'darwin' || process.env.NEXUS_NO_NESTED_SANDBOX === '1')
confined('starts a system executable without project or network access', async () => {
  const guard = await guardOf('darwin')
  expect(guard.needs).toBe('nothing')
  const [program, ...args] = guard.wrap(['/usr/bin/true'], { read: [], write: [], network: false })
  const result = spawnSync(program!, args, { encoding: 'utf8', timeout: 3000 })
  expect(result.error).toBeUndefined()
  expect(result.signal, result.stderr).toBeNull()
  expect(result.status, result.stderr).toBe(0)
})

confined('denies outbound connections', async () => {
  const guard = await guardOf('darwin')
  expect(guard.needs).toBe('nothing')
  const [program, ...args] = guard.wrap(['/usr/bin/nc', '-vz', '127.0.0.1', '1'], { read: [], write: [], network: false })
  const result = spawnSync(program!, args, { encoding: 'utf8', timeout: 3000 })
  expect(result.stderr).toMatch(/operation not permitted/i)
})

const withCompiler = test.skipIf(process.platform !== 'darwin' || process.env.NEXUS_NO_NESTED_SANDBOX === '1' || !process.env.NEXUS_ELECTRON_LATEX)
withCompiler('confines real TeX reads, writes, and shell escapes', async ({ onTestFinished }) => {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'guard-')))
  const home = await mkdtemp(join(tmpdir(), 'latex-test-'))
  onTestFinished(async () => {
    await rm(root, { recursive: true, force: true })
    await rm(home, { recursive: true, force: true })
  })
  const folder = join(root, 'project "quoted"')
  const cwd = join(root, 'run')
  const cache = join(root, 'cache')
  const shipped = process.env.NEXUS_ELECTRON_LATEX!
  const program = await realpath(join(shipped, 'tectonic'))
  const seed = join(shipped, 'cache')
  await cp(seed, cache, { recursive: true })
  await mkdir(folder)
  await mkdir(cwd)
  const secret = join(home, 'outside.tex')
  await writeFile(secret, '\\typeout{READ-OUTSIDE}')
  const guard = await guardOf('darwin')
  const main = join(folder, 'main.tex')
  async function check(body: string) {
    await writeFile(main, '\\documentclass{article}\n\\begin{document}\nHello\n' + body + '\n\\end{document}')
    const lines: string[] = []
    const end = await run({
      program, args: ['-X', 'compile', '--untrusted', '--keep-logs', '--outdir', cwd],
      tree: { folder, inside: folder, main }, cwd, env: { TECTONIC_CACHE_DIR: cache },
      may: { read: [folder], write: [cwd, cache], network: false },
      signal: AbortSignal.timeout(60000), onLine: line => lines.push(line),
    }, guard)
    return { ...end, lines }
  }
  const marker = join(cwd, 'marker')
  const shell = '\\immediate\\write18{/usr/bin/touch ' + marker + '}'
  const plain = await check(shell)
  expect(plain.code, plain.lines.join('\n')).toBe(0)
  await check(shell + '\n\\input{|"touch marker"}')
  await expect(access(marker)).rejects.toThrow()
  const read = await check('\\input{' + secret + '}')
  expect(read.code).not.toBe(0)
  expect(await readFile(join(cwd, 'main.log'), 'utf8')).not.toContain('READ-OUTSIDE')
  for (const path of [join(root, 'escaped.tex'), '../escaped.tex']) {
    const write = await check('\\newwrite\\file\\immediate\\openout\\file=' + path + '\n\\immediate\\write\\file{escaped}')
    expect(write.code).not.toBe(0)
    await expect(access(join(root, 'escaped.tex'))).rejects.toThrow()
  }
}, 300000)

withCompiler('protects existing, new and linked shared package paths in both phases', async ({ onTestFinished }) => {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'cache-')))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const folder = join(root, 'paper')
  const main = join(folder, 'main.tex')
  const cache = join(root, 'cache')
  const shipped = process.env.NEXUS_ELECTRON_LATEX!
  const program = await realpath(join(shipped, 'tectonic'))
  await cp(join(shipped, 'cache'), cache, { recursive: true })
  await mkdir(folder)
  await symlink(cache, join(folder, 'link'))
  const existing = join(cache, 'probe.tex')
  const missing = join(cache, 'new.tex')
  await writeFile(existing, 'original')
  const guard = await guardOf('darwin')
  expect(guard.needs).toBe('nothing')
  async function check(doc: string, network: boolean, body: string) {
    const dir = join(root, doc)
    await mkdir(dir, { recursive: true })
    const cwd = await mkdtemp(join(dir, 'r-'))
    await mkdir(join(cwd, 'out'))
    await writeFile(main, '\\documentclass{article}\n\\begin{document}Hello\n' + body + '\n\\end{document}')
    return compile({
      program, args: ['--format', 'nexus', '--only-cached'], cwd, tree: { folder, inside: folder, main },
      guard: { needs: network ? 'trust' : 'nothing', wrap: guard.wrap },
      packages: {
        ready: async () => {}, program: () => program, env: () => ({ TECTONIC_CACHE_DIR: cache }),
        recipe: async () => ({ args: [], beside: {} }), folders: { read: [cache], write: [cache] },
      },
      signal: AbortSignal.timeout(30000), progress: () => {},
    })
  }
  for (const network of [false, true]) {
    for (const path of [existing, missing, join(folder, 'link/probe.tex')]) {
      const body = '\\newwrite\\w\\immediate\\openout\\w=' + path + '\n\\immediate\\write\\w{changed}'
      const result = await check('writer', network, body)
      expect(result.ok).toBe(false)
      expect(await readFile(existing, 'utf8')).toBe('original')
      await expect(access(missing)).rejects.toThrow()
    }
  }
  const read = await check('reader', false, '\\input{' + existing + '}')
  expect(read.ok, JSON.stringify(read.problems)).toBe(true)
}, 300000)

test.skipIf(process.platform !== 'darwin')('resolves linked paths before building the sandbox profile', async ({ onTestFinished }) => {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'linked-')))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const paths = ['program', 'cache', 'project', 'data'].map(name => join(root, name))
  for (const path of paths) {
    if (path === paths[0]) await writeFile(path, '')
    else await mkdir(path)
    await symlink(path, path + '-link')
  }
  const guard = await guardOf('darwin')
  const args = guard.wrap([paths[0] + '-link'], {
    read: [paths[1] + '-link', paths[2] + '-link'], write: [paths[3] + '-link'], network: false,
  })
  const values = args.filter(arg => /^P\d+=/.test(arg)).map(arg => arg.slice(arg.indexOf('=') + 1))
  for (const path of paths) expect(values).toContain(path)
})

test.skipIf(process.platform !== 'darwin' || !process.env.NEXUS_ELECTRON_LATEX)(
  'compiles offline from an empty data folder through linked paths',
  async ({ onTestFinished }) => {
    const dir = await mkdtemp(join(tmpdir(), 'offline-'))
    onTestFinished(() => rm(dir, { recursive: true, force: true }))
    const root = join(dir, 'data')
    const folder = join(dir, 'project')
    const shipped = join(dir, 'shipped')
    await mkdir(join(dir, 'empty'))
    await mkdir(join(dir, 'source'))
    await symlink(join(dir, 'empty'), root)
    await symlink(join(dir, 'source'), folder)
    await symlink(process.env.NEXUS_ELECTRON_LATEX!, shipped)
    const packages = packagesOf(shipped, root)
    await packages.ready()
    const main = join(folder, 'article.tex')
    await writeFile(main, String.raw`\documentclass{article}
\usepackage{amsmath,hyperref,tikz}
\begin{document}Offline $x^2$\end{document}`)
    const cwd = join(root, 'doc/run')
    await mkdir(join(cwd, 'out'), { recursive: true })
    const guard = await guardOf(process.env.NEXUS_NO_NESTED_SANDBOX === '1' ? 'linux' : 'darwin')
    const recipe = await packages.recipe(main)
    const phases: boolean[] = []
    const result = await compile({
      cwd, packages, program: packages.program()!, args: [...recipe.args, '--only-cached'],
      tree: { folder, inside: folder, main }, signal: AbortSignal.timeout(30000), progress: () => {},
      guard: {
        needs: 'nothing',
        wrap(command, may) {
          phases.push(may.network)
          if (may.network) throw new Error('Unexpected download')
          return guard.wrap(command, may)
        },
      },
    })
    expect(phases).toEqual([false])
    expect(result.ok, JSON.stringify(result)).toBe(true)
    expect((await readFile(join(cwd, 'out/article.pdf'))).subarray(0, 5).toString()).toBe('%PDF-')
  },
)
