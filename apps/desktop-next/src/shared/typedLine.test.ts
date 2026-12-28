import { execFileSync } from 'node:child_process'
import { describe, expect, it } from 'vitest'
import { typedLine } from './typedLine'

/** What a shell prints for the line that is typed into it. */
const typed = (command: string) => execFileSync('bash', { input: typedLine(command).replace(/\r$/, '\n') }).toString()

describe('a command of the app’s own, typed into a shell', () => {
  it('prints the marker, then what the command prints', () => {
    expect(typed('GH=1 printf "%s\\n" "it\'s $((1 + 1))"')).toBe("nexus-begin\nit's 2\n")
  })

  it('ends the shell with the command’s code', () => {
    expect(() => typed('exit 3')).toThrow(expect.objectContaining({ status: 3 }))
  })

  it('does not carry the marker in the line, which the shell echoes', () => {
    expect(typedLine('true')).not.toContain('nexus-begin')
  })
})
