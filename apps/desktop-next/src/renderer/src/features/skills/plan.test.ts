import { describe, expect, it } from 'vitest'
import type { Install } from '@shared/rest/catalog'
import { planSetup } from './plan'

const item: Install = {
  handle: 'maya',
  slug: 'kit',
  kind: 'setup',
  title: 'Kit',
  trust: '',
  contentHash: 'h',
  version: 1,
  revision: '',
  skills: [{ name: 'entry', content: '---\nname: careful-review\ndescription: x\n---\n' }],
  rules: [{ name: 'Style', content: 'Keep changes small.' }],
  servers: [],
  source: '',
  theme: null,
}

describe('adding a setup', () => {
  it('adds once, and nothing the second time', () => {
    const first = planSetup(item, { skills: [], instructions: 'Mine.' })
    expect(first.skills.map((s) => s.name)).toEqual(['careful-review'])
    expect(first.instructions).toBe('Mine.\n\n## From maya/kit: Style\n\nKeep changes small.\n')
    const second = planSetup(item, { skills: ['Careful-Review'], instructions: first.instructions })
    expect([second.skills, second.instructions]).toEqual([[], null])
    expect(second.steps.map((s) => s.skip)).toEqual(['A skill with this name is already in Nexus', 'Already in your instructions'])
  })

  it('writes no instructions it has not read', () => {
    expect(planSetup(item, { skills: [], instructions: null }).instructions).toBeNull()
  })
})
