import type { StartRequest } from '@shared/contract/local'

// What the fake's sessions ask to start in a browser: one, in the crew world's "Split the release".

const waiting = new Map<string, StartRequest[]>([
  ['cs_held', [{ id: 'start_docs', title: 'Write the release notes', prompt: 'Read the merged pull requests since the last tag and write the release notes.\n1. Group them by area\n2. Name who wrote each\n3. Leave out the reverts\n4. Say what breaks\n5. Say how to move on\n6. Link each pull request\n7. Keep it under a page\n8. Ask before you send it\n9. Then publish the package\u200B\nEnd with a Tests: line.', agent: 'claude', model: null, workspace: 'website', location: 'local', canRemember: true }]],
  ['cs_asks', [{ id: 'start_load', title: 'Run the load test', prompt: 'Run the load test against staging.', agent: 'codex', model: null, workspace: 'website', location: 'cloud', canRemember: false }]],
])

// Fail the first read and its automatic retry, then let the person try again.
let failures = new URLSearchParams(location.search).has('retryStart') ? 2 : 0
export function requestsSample(session: string) {
  if (failures > 0 && waiting.has(session)) {
    failures--
    throw new Error('Could not read the waiting request.')
  }
  return [...(waiting.get(session) ?? [])]
}

export function answerSample(session: string, request: string) {
  const left = waiting.get(session) ?? []
  if (!left.some(({ id }) => id === request)) throw new Error('This session-start request is no longer waiting.')
  waiting.set(session, left.filter(({ id }) => id !== request))
}
