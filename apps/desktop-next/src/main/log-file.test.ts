import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, vi } from 'vitest'
import { logFile } from './log-file'

test('keeps lines without secrets, and one older file past the size limit', () => {
  const dir = mkdtempSync(join(tmpdir(), 'nexus-log-'))
  try {
    const write = logFile(join(dir, 'logs'), 80)
    for (const line of ['one Authorization: Bearer abc123 key sk-abcdefghijklmnop', 'two '.repeat(10), 'three']) {
      write.add(line)
      write.flush()
    }
    expect(readFileSync(join(dir, 'logs', 'desktop.1.log'), 'utf8')).toBe('one Authorization: Bearer [redacted] key [redacted]\n')
    expect(readFileSync(join(dir, 'logs', 'desktop.log'), 'utf8')).toBe(`${'two '.repeat(10)}\nthree\n`)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('lines wait together, keep their order, and a flush writes them at once', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'nexus-log-'))
  const read = () => readFileSync(join(dir, 'desktop.log'), 'utf8')
  try {
    const log = logFile(dir)
    log.add('one')
    log.add('two')
    expect(() => read()).toThrow()
    await vi.waitFor(() => expect(read()).toBe('one\ntwo\n'))
    log.add('three')
    log.flush()
    expect(read()).toBe('one\ntwo\nthree\n')
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})
