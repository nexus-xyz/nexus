import { describe, expect, it } from 'vitest'
import { byService, decidedText, merchantFacts, revokeBody, revokedText, spendLine, stoppedText, tiers, usesCsv } from './words'

it('takes a limit as a person types it, and none over what the organization allows', () => {
  expect(['50', '$49.9', ' $ 200 ', '0'].map((typed) => spendLine(typed, '200.00'))).toEqual([{ usd: '50.00' }, { usd: '49.90' }, { usd: '200.00' }, { usd: '0.00' }])
  for (const typed of ['', 'ten', '-5', '1.234', '5e2', '1,000']) expect(spendLine(typed, '200.00'), typed).toHaveProperty('wrong')
  expect(spendLine('200.01', '200.00')).toEqual({ wrong: 'Your organization allows $200 at most.' })
})

it('names no organization to somebody who has none', () => {
  expect(JSON.stringify([tiers({ spendLimitUsd: '50.00' }, true), spendLine('201', '200.00', true)])).not.toMatch(/organi[sz]ation/i)
  // Every file it shares leaves the account, so it always asks.
  const [, asks, always] = tiers({ spendLimitUsd: '50.00' }, true)
  expect(asks!.items.join()).not.toContain('Share')
  expect(always!.items).toContain('Share a file')
})

it('says that every purchase is confirmed when nothing may be spent', () => {
  const [, asks, always] = tiers({ spendLimitUsd: '0.00' })
  expect(asks!.items.join()).not.toContain('Spend')
  expect(always!.items).toContain('Spend anything')
})

it('says what revoking takes away, and what stays', () => {
  const account = { connector: 'google-calendar', account: 'sam@example.com', mine: true, reads: [], writes: [], never: [] }
  const view = { pause: { paused: false }, links: [{ id: 'a', label: 'Slack' }, { id: 'b', label: 'Telegram' }], accounts: [account, { ...account, mine: false }] }
  expect(revokeBody(view)).toBe('Ends your 2 agent links: Slack and Telegram. Disconnects your account: Google Calendar (sam@example.com). Accounts of your organization stay connected. You can reconnect one at a time.')
  // What could not be read is not told as nothing.
  expect(revokeBody({ ...view, links: [], linksError: 'x', accounts: [], accountsError: 'x' })).toContain('Ends every agent link you have. Disconnects every account of yours.')
  expect(revokedText({ links: 1, accounts: 0, failed: 2 })).toBe("Ended 1 agent link and disconnected 0 accounts. 2 couldn't be ended. Try again.")
})

it('puts the accounts of one service together, the person’s own first', () => {
  const one = (connector: string, account: string, mine: boolean) => ({ connector, account, mine })
  expect(byService([one('github', 'acme', false), one('linear', 'sam', true), one('github', 'sam', true)]).map((a) => a.account)).toEqual(['sam', 'acme', 'sam'])
})

describe('passwords and payment methods', () => {
  it('says what a yes allows, and never that something was filled in', () => {
    const ask = { name: 'Blue Air', site: 'blueair.example' }
    expect(decidedText(ask, 'approved', null)).toBe('Approved. Nexus may use Blue Air on blueair.example once.')
    expect(decidedText(ask, 'phone', null)).toMatch(/on your phone/)
    expect(stoppedText('Blue Air', 0)).toMatch(/Nothing was using it/)
    expect(stoppedText('Blue Air', 2)).toMatch(/stopped 2 tasks/)
    expect(merchantFacts({ id: 'm', name: 'x', amount: '60', per: 'order', approval: 'off' })).toBe('Nexus cannot pay here')
  })
  it('exports one line for each use, with nothing that a spreadsheet would run', () => {
    expect(usesCsv([{ at: '2026-12-25T10:00:00Z', what: '=1+1', with: null, approved: 'You "here"', result: 'Done' }]).split('\n')[1]).toBe(`"2026-12-25T10:00:00Z","'=1+1","—","You ""here""","Done"`)
  })
})
