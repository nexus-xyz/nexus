import { describe, expect, it } from 'vitest'
import { folderOf, shortIn, shortInput, splitPath } from './agentFolder'

const WT = '/tmp/claude-1000/-home-rfluid-nexus-xyz/ae8b4b00/scratchpad/wt-pr2'

describe('the folder a sub-agent works in', () => {
  it('is where its first command goes with cd', () => {
    expect(folderOf(['ls', `cd ${WT} && git status`, 'cd /elsewhere && ls'])).toBe(WT)
    expect(folderOf([`cd "${WT}/" ; ls`])).toBe(WT)
    expect(folderOf([`cd '/with space/x'`])).toBe('/with space/x')
    expect(folderOf(['cd ~/code/app && ls'])).toBe('~/code/app')
    expect(folderOf(['cd C:\\code\\app && dir'])).toBe('C:\\code\\app')
    expect(folderOf(['cd /'])).toBe('/')
  })

  it('is not known from a relative cd, a cd later in a command, or none', () => {
    expect(folderOf(['cd app && ls'])).toBeUndefined()
    expect(folderOf([`git status && cd ${WT}`])).toBeUndefined()
    expect(folderOf([`cd ${WT} | cat`])).toBeUndefined()
    expect(folderOf([])).toBeUndefined()
  })
})

describe('a step said from that folder', () => {
  it('loses the folder before each path, and a cd to it at the start', () => {
    expect(shortIn(`${WT}/agents/claude/profile.ts`, WT)).toBe('agents/claude/profile.ts')
    expect(shortIn(`cd ${WT} && rg -n allowedTools ${WT}/agents`, WT)).toBe('rg -n allowedTools agents')
    expect(shortIn(`cd "${WT}/"; ls`, WT)).toBe('ls')
    expect(shortIn(`ls ${WT}`, WT)).toBe('ls .')
    expect(shortIn(`diff "${WT}" ${WT}/a`, WT)).toBe('diff "." a')
  })

  it('keeps a path that only starts with the same letters, and text without the folder', () => {
    expect(shortIn(`${WT}-old/a.ts`, WT)).toBe(`${WT}-old/a.ts`)
    expect(shortIn('npm test', WT)).toBe('npm test')
    expect(shortIn(`${WT}/a`, undefined)).toBe(`${WT}/a`)
    expect(shortIn('/a/b', '/')).toBe('/a/b')
  })

  it('shortens each text of an input, and keeps the same input when nothing changes', () => {
    const input = { file_path: `${WT}/a.ts`, limit: 20 }
    expect(shortInput(input, WT)).toEqual({ file_path: 'a.ts', limit: 20 })
    const other = { command: 'npm test', limit: 20 }
    expect(shortInput(other, WT)).toBe(other)
    expect(shortInput(input, undefined)).toBe(input)
  })

  it('splits a path into its folder and its name', () => {
    expect(splitPath('agents/claude/profile.ts')).toEqual({ dir: 'agents/claude/', name: 'profile.ts' })
    expect(splitPath('src\\a.ts')).toEqual({ dir: 'src\\', name: 'a.ts' })
    expect(splitPath('profile.ts')).toEqual({ dir: '', name: 'profile.ts' })
    expect(splitPath('agents/')).toEqual({ dir: '', name: 'agents/' })
  })
})
