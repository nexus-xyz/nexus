import { expect, it } from 'vitest'
import claude from '../../../../../../../../crates/nexus-workbench/src/claude_trust.rs?raw'
import muse from '../../../../../../../../crates/nexus-workbench/src/muse/trust.rs?raw'
import { SAID, TRUST_NOTE } from './trustWords'

// The engine's own words: a change there fails here, not in a transcript that shows the raw line.
const notices = [
  /const NOTICE: &str = "([^"]+)"/.exec(claude)![1]!,
  /notice: "(This project's own OpenCode[^"]+)"/.exec(claude)![1]!,
  /notice: "([^"]+)"/.exec(muse)![1]!,
]

it("reads each agent's line about a project's own settings, Muse Code's too", () => {
  const said = notices.map((notice) => SAID.exec(`${notice} (2 hooks). It uses only your own settings here.`)?.slice(1, 4))
  expect(said).toEqual([
    ['Claude', 'settings', '2 hooks'],
    ['OpenCode', 'config', '2 hooks'],
    ['Muse Code', 'config', '2 hooks'],
  ])
  for (const notice of notices) expect(TRUST_NOTE.test(notice)).toBe(true)
})

it('leaves any other notice alone', () => {
  expect(TRUST_NOTE.test("This pull request's own Claude settings are off")).toBe(false)
  expect(SAID.exec('Nexus closed while this session was working.')).toBeNull()
})
