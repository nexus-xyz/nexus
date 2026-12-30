import { expect, test } from 'vitest'
import { guardOf, type Guard } from './guard'
import { compile, run } from './run'

const guard: Guard = { needs: 'trust', wrap: command => command }

function execute(script: string, onLine = (_line: string) => {}, signal = new AbortController().signal, wrapper = guard) {
  const cwd = process.cwd()
  return run({
    program: process.execPath, args: ['-e', script], tree: { folder: cwd, inside: cwd, main: 'main.tex' },
    cwd, env: {}, may: { read: [], write: [], network: false }, signal, onLine,
  }, wrapper)
}

test('streams lines and kills the compiler within 100 ms of cancel', async () => {
  const samples = []
  for (let i = 0; i < 5; i++) {
    const controller = new AbortController()
    let start = 0
    let pid = 0
    const result = await execute('console.log(process.pid); setInterval(() => {}, 1000)', line => {
      pid = Number(line)
      start = performance.now()
      controller.abort()
    }, controller.signal)
    samples.push(performance.now() - start)
    expect(result.why).toBe('aborted')
    expect(pid).toBeGreaterThan(0)
    expect(() => process.kill(pid, 0)).toThrow()
  }
  const median = samples.sort((a, b) => a - b)[2]!
  console.info('Cancel to process exit (ms)', median)
  expect(median).toBeLessThan(100)
})

test('caps unterminated output across both pipes', async () => {
  const result = await execute("process.stdout.write('x'.repeat(5000000)); process.stderr.write('x'.repeat(5000000))")
  expect(result.why).toBe('too-big')
})

test.skipIf(process.platform === 'win32')('ends an endless loop at the CPU limit', async () => {
  const limited = await guardOf('linux')
  const result = await execute('for (;;) {}', undefined, undefined, {
    ...limited, wrap: (command, may) => limited.wrap(command, may).map(arg => arg.replace('ulimit -S -t 180', 'ulimit -S -t 1')),
  })
  expect(result.why).toBe('too-long')
})

test('delivers trailing text and excludes unrelated environment values', async () => {
  const lines: string[] = []
  await execute("process.stdout.write(String(process.env.USER) + ':' + process.env.PATH)", line => lines.push(line))
  expect(lines).toEqual(['undefined:'])
})

test('retries an uncached bundle with network once and then reports offline', async () => {
  const phases: boolean[] = []
  const cwd = process.cwd()
  const result = await compile({
    program: process.execPath, cwd, args: [], tree: { folder: cwd, inside: cwd, main: 'main.tex' },
    signal: AbortSignal.timeout(5000), progress: () => {},
    packages: {
      ready: async () => {}, program: () => process.execPath, env: () => ({}),
      recipe: async () => ({ args: [], beside: {} }), folders: { read: [], write: [] },
    },
    guard: {
      needs: 'nothing',
      wrap(_, may) {
        phases.push(may.network)
        return [process.execPath, '-e', 'console.error("this bundle isn\'t cached, and we couldn\'t get it from the internet"); process.exitCode = 101']
      },
    },
  })
  expect(phases).toEqual([false, true])
  expect(result.trouble).toBe('offline')
})
