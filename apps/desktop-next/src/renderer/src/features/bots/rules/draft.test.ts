import { expect, it } from 'vitest'
import { draftFix, ownerHelp, worksIn } from './draft'

const draft = { name: 'Triage', job: 'Sort issues', owner: 'person' as const, agent: 'claude', projects: [] }

it('asks for a name, one that is free, and a job', () => {
  expect(draftFix(draft, ['Docs'])).toBeUndefined()
  expect(draftFix({ ...draft, name: '  ' }, [])?.words).toBe('Give the bot a name.')
  expect(draftFix(draft, [' triage '])).toEqual({ field: 'name', words: 'You have a bot with this name. Pick another.' })
  expect(draftFix({ ...draft, job: '\n' }, [])?.field).toBe('job')
})
it('never puts a company bot on the plan of a person', () => {
  expect(draftFix({ ...draft, owner: 'company', pays: 'plan' }, [])?.field).toBe('owner')
  expect(draftFix({ ...draft, owner: 'company', pays: 'credits' }, [])).toBeUndefined()
})
it('names the projects that were picked', () => {
  expect([[], ['Web'], ['Web', 'API'], ['Web', 'API', 'Docs']].map(worksIn)).toEqual(['Pick projects', 'Web', 'Web and API', 'Web and 2 more'])
})
it('says whom it acts as and who pays', () => {
  const pays = { payer: 'budget' as const, plan: 'Claude plan', budget: 'Acme budget' }
  const mine = { org: 'Acme', admin: true, company: false, name: 'Triage', person: 'Ada Byron', pays }
  expect(ownerHelp(mine)).toBe('Acts as you. Billed to the Acme budget. Its work is signed “Triage, for Ada”.')
  expect(ownerHelp({ ...mine, admin: false, name: '', pays: { ...pays, payer: 'plan' } })).toBe('Acts as you. Billed to your plan. Only Acme admins can make company bots.')
  expect(ownerHelp({ ...mine, company: true })).toContain("Acme's budget")
})
