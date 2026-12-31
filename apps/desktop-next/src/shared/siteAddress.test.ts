import { expect, test } from 'vitest'
import { fromSite, owned, toSite } from './siteAddress'

test('a view has the address the website always had for it, and is read back from it', () => {
  for (const [app, site] of [
    ['/', ''],
    ['/session/cs_1', '/sessions/cs_1'],
    ['/session/cs_1/pull/12', '/sessions/cs_1/pull/12'],
    ['/bot/bot_1?tab=history', '/bots/bot_1?tab=history'],
    ['/session/cs_1?message=chm_Vb-7_x', '/sessions/cs_1#m-chm_Vb-7_x'],
    ['/inbox', '/notifications'],
    ['/inbox?view=needs', '/notifications?tab=requests'],
    ['/inbox?view=agents', '/notifications?tab=agents'],
    ['/inbox?view=unread', '/notifications?view=unread'],
    ['/library?tab=pages', '/library?tab=pages'],
    ['/channel/ops%2Fdeploys', '/board/ops%2Fdeploys'],
    ['/channel/general?thread=4&message=9', '/board/general?thread=4&message=9'],
    ['/settings?section=appearance', '/settings/preferences'],
    ['/settings?section=shortcuts', '/settings/preferences#shortcuts'],
    ['/settings?section=agents', '/settings/subscriptions'],
    ['/settings?section=cloud-machines', '/settings/cloud-machines'],
    ['/settings?section=members&row=invite', '/settings/members#invite'],
    ['/settings?section=usage', '/usage'],
    ['/settings?section=bots', '/bots'],
    ['/settings?section=assistant&row=privacy', '/settings/assistant#privacy'],
    ['/settings?section=memory', '/settings/assistant/memory'],
  ] as const) {
    expect(toSite(app)).toBe(site)
    const [, path, search, hash] = /^([^?#]*)(\?[^#]*)?(#.*)?$/.exec(site)!
    expect(fromSite(path!, search, hash)).toBe(app)
  }
})

test('old addresses open what they were for', () => {
  expect(fromSite('/sessions/cloud/cs_9/')).toBe('/session/cs_9')
  expect(fromSite('/sessions/cloud')).toBe('/')
  expect(fromSite('/settings/connectors', '?view=requests')).toBe('/settings?section=connector-rules')
  expect(fromSite('/pages')).toBe('/library?tab=yours')
  expect(fromSite('/artifacts/external')).toBe('/settings?section=external-shares')
  expect(fromSite('/meetings/mtg_1')).toBe('/meeting/mtg_1')
  expect(toSite('/meeting/mtg_1')).toBe('/meetings/mtg_1')
  expect(fromSite('/meetings/notes')).toBe('/meetings?tab=notes')
  expect(fromSite('/meetings/series')).toBe('/meetings?tab=recurring')
  expect(toSite('/meetings?tab=notes')).toBe('/meetings?tab=notes')
  expect(fromSite('/apps')).toBe('/settings?section=apps')
  expect(fromSite('/apps', '?app=app_1')).toBe('/settings?section=apps&row=app_1')
  expect(toSite('/settings?section=apps&row=app_1')).toBe('/apps#app_1')
  expect(fromSite('/apps', '', '#app_1')).toBe('/settings?section=apps&row=app_1')
  expect(fromSite('/artifacts/art_1')).toBe('/library?open=art_1')
  expect(fromSite('/pages/pag_1', '?v=3')).toBe('/library?v=3&open=page%3Apag_1')
  expect(fromSite('/board', '?channel=general&thread=4')).toBe('/channel/general?thread=4')
  expect(fromSite('/notifications', '?tab=mentions')).toBe('/inbox')
  expect(fromSite('/sessions/cloud/cs_9', '', '#m-7')).toBe('/session/cs_9?message=7')
  expect(fromSite('/sessions/cs_9', '', '#top')).toBe('/session/cs_9')
  expect(fromSite('/agent')).toBe('/nexus')
  expect(fromSite('/agent', '?c=c-12.a')).toBe('/session/c-12.a')
  expect(fromSite('/agent', '?c=../x')).toBe('/nexus')
  expect(fromSite('/agent', '?view=memory')).toBe('/settings?section=memory')
  expect(fromSite('/settings/assistant/vault')).toBe('/settings?section=assistant&row=vault')
  expect(fromSite('/agent', '?view=discover')).toBe('/nexus')
  expect(fromSite('/settings')).toBe('/settings?section=appearance')
  expect(fromSite('/settings/preferences', '', '#theme')).toBe('/settings?section=appearance&row=theme')
})

test('what the app has no view for stays unknown, and nothing throws', () => {
  for (const path of ['/meetings/m_1/x', '/agent/x', '/a/b/c/d']) expect(fromSite(path)).toBeUndefined()
  expect(fromSite('/settings/%')).toBeUndefined()
  expect(toSite('/gallery')).toBeUndefined()
})

test('the website says which pages are the app’s', () => {
  const owns = [{ pattern: '' }, { pattern: '/sessions/:id', not: ['cloud'] }, { pattern: '/settings/preferences' }]
  expect(owned('', owns)).toBe(true)
  expect(owned('/sessions/cs_1?x=1', owns)).toBe(true)
  expect(owned('/settings/preferences#shortcuts', owns)).toBe(true)
  expect(owned('/sessions/cloud', owns)).toBe(false)
  expect(owned('/settings/billing', owns)).toBe(false)
})

test('each page of Settings that the website has too is at its address', () => {
  for (const [app, site] of [
    ['overview', '/overview'],
    ['usage-calls', '/usage/calls'],
    ['usage-agents', '/usage/coding-agents'],
    ['usage-limits', '/settings/budgets'],
    ['model-providers', '/models/providers'],
    ['referrals', '/referrals'],
    ['teams&row=team%3Aweb', '/settings/teams/web'],
  ]) {
    expect(toSite(`/settings?section=${app}`)).toBe(site)
    expect(fromSite(site!)).toBe(`/settings?section=${app}`)
  }
  expect(fromSite('/members')).toBe('/settings?section=members')
  expect(fromSite('/usage/breakdown', '?by=team')).toBe('/settings?by=team&section=usage')
  expect(fromSite('/repositories/review', '?repo=acme%2Fapi')).toBe('/settings?row=acme%2Fapi&section=repositories')
  expect(fromSite('/spend')).toBe('/settings?section=usage&by=product')
  expect(fromSite('/products/wiki')).toBe('/settings?section=usage&by=product')
  expect(fromSite('/spend/calls/call_9')).toBe('/settings?section=usage-calls&call=call_9')
  expect(fromSite('/usage/calls', '?call=call_9&status=failed')).toBe('/settings?call=call_9&status=failed&section=usage-calls')
  expect(fromSite('/analytics', '?days=30')).toBe('/settings?days=30&section=usage')
  expect(fromSite('/observe', '?view=usage&team=web')).toBe('/settings?team=web&section=usage')
  expect(fromSite('/observe', '?view=spend&model=m&from=2026-12-01&to=2026-12-03')).toBe('/settings?model=m&from=2026-12-01&to=2026-12-03&section=usage-calls')
  expect(fromSite('/observe', '?view=sessions&agent=codex')).toBe('/settings?view=sessions&agent=codex&section=usage-calls')
  expect(fromSite('/repositories', '?notice=Linked')).toBe('/settings?notice=Linked&section=repositories')
  expect(fromSite('/billing')).toBe('/settings?section=billing')
  expect(fromSite('/settings/data', '', '#retention-days')).toBe('/settings?row=retention-days&section=data')
})
