import { describe, expect, it } from 'vitest'
import type { SetupFound } from '@shared/contract/setup'
import { plan } from './setupPlan'

const row = (kind: SetupFound['kind'], name: string, content = name): SetupFound => ({ key: name + content, source: 'Codex', project: false, kind, name, origin: '~/x', content, notes: [], picked: true })

describe('setup plan', () => {
  it('adds to what is there and never replaces it', () => {
    const made = plan([row('skill', 'review'), row('skill', 'deploy'), row('skill', 'deploy', 'other'), row('instructions', 'AGENTS.md', 'Be brief.'), row('mcp', 'sentry')], ['Review'], 'Mine.\n')
    expect(made.skills.map((s) => s.name)).toEqual(['deploy'])
    expect(made.instructions).toBe('Mine.\n\n## From Codex: ~/x\n\nBe brief.\n')
    expect(made.skipped).toEqual(['deploy: another selected skill has the same name'])
    expect(plan([row('instructions', 'a', 'Mine.')], [], 'Mine.').instructions).toBeNull()
  })
})
