import { describe, expect, it } from 'vitest'
import { detailsCommand, parseDetails, plan, threadCommand } from './details'
import { mergeCommand, parsePull, problem, toFix, viewCommand } from './gh'

const answer = {
  number: 12,
  title: 'Fix the redirect',
  url: 'https://github.com/acme/web/pull/12',
  state: 'OPEN',
  isDraft: false,
  mergeable: 'CONFLICTING',
  baseRefName: 'main',
  headRefOid: 'a'.repeat(40),
  statusCheckRollup: [
    { name: 'test', status: 'COMPLETED', conclusion: 'FAILURE', detailsUrl: 'https://ci/1' },
    { name: 'build', status: 'IN_PROGRESS' },
    { context: 'preview', state: 'SUCCESS' },
  ],
  reviews: [{ author: { login: 'ada' }, state: 'CHANGES_REQUESTED', body: 'Add a test.' }, { state: 'PENDING' }],
}

describe('gh', () => {
  it('reads a pull request among other lines', () => {
    const pull = parsePull(`motd\n${JSON.stringify(answer, null, 2)}\n`)
    expect(pull.checks.map((c) => c.state)).toEqual(['failed', 'running', 'passed'])
    expect(pull.reviews).toHaveLength(1)
    expect(toFix(pull)).toContain('- `test`')
    expect(toFix(pull)).toContain('> Add a test.')
    expect(pull.reviews[0]!.from).toBe('unknown')
  })

  it.each(['MERGED', 'CLOSED'])('offers no fix for a %s pull request', (state) => {
    expect(toFix(parsePull(JSON.stringify({ ...answer, state })))).toBeUndefined()
  })

  it('puts nothing but a number and a commit into the shell', () => {
    expect(() => viewCommand('1; rm -rf /')).toThrow()
    expect(() => mergeCommand('1', 'squash', '$(x)')).toThrow()
    expect(mergeCommand('1', 'squash', 'b'.repeat(40))).toContain('pr merge 1 --squash')
  })

  it('says why gh could not answer', () => {
    expect(problem('zsh: command not found: gh').title).toBe('GitHub CLI not found')
    expect(problem('To get started, run: gh auth login').title).toBe('Not signed in to GitHub')
  })
})

describe('the merge plan', () => {
  const pull = parsePull(JSON.stringify({ ...answer, mergeable: 'MERGEABLE', statusCheckRollup: [{ name: 'test', status: 'IN_PROGRESS' }], reviews: [] }))
  const details = parseDetails(
    JSON.stringify({ data: { repository: { squashMergeAllowed: true, autoMergeAllowed: true, pullRequest: { headRefOid: 'a'.repeat(40), mergeStateStatus: 'BLOCKED', commits: { nodes: [{ commit: { statusCheckRollup: { contexts: { nodes: [{ name: 'test', isRequired: true }] } } } }] } } } } }),
  )

  it('waits for a required check where the repository allows it, and says why when it does not', () => {
    expect(plan(pull, details).action).toBe('auto')
    expect(plan(pull, { ...details, autoAllowed: false })).toEqual({ blocked: ["Required checks are still running, and the repository doesn't allow auto-merge."] })
    expect(plan(pull, { ...details, queue: true }).action).toBe('queue')
    expect(plan({ ...pull, decision: 'CHANGES_REQUESTED' }, details).action).toBeUndefined()
  })

  it('keeps words of a reply out of the shell, and refuses a link that is not a pull request', () => {
    const command = threadCommand('https://github.com/acme/web/pull/12', 'PRRT_1', 'reply', "'; rm -rf ~ #\n$(id)")
    expect(command).not.toContain('rm -rf')
    expect(() => detailsCommand('https://github.com/acme/web/pull/12;id')).toThrow()
    expect(() => threadCommand('https://github.com/acme/web/pull/12', 'a b', 'resolve')).toThrow()
  })
})
