import { expect, it } from 'vitest'
import { slackPage } from './board/calls'

it('opens only Slack’s own consent page', () => {
  expect(slackPage('https://slack.com/oauth/v2/authorize?state=x')).toBe(true)
  for (const address of ['file:///tmp/login', 'https://slack.com@example.org/oauth/v2/authorize', 'https://slack.com/other', 'http://slack.com/oauth/v2/authorize', 'nonsense']) expect(slackPage(address)).toBe(false)
})
