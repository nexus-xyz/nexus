import { expect, it } from 'vitest'
import { artifactsCsv, cloudCsv } from './usageFiles'

const cloud = { sessions: 2, hours: 5, planHours: 4, since: '', days: [{ date: '2026-12-01', count: null }, { date: '2026-12-02', count: 5 }], people: [], plan: null }

it('leaves a cell empty where nothing was counted, and never makes it 0', () => {
  const lines = cloudCsv(cloud, [{ name: 'Ana', sessions: 2, hours: 5, planHours: 4, spentUsd: null }], null, null).split('\r\n')
  expect(lines[1]).toBe('Total,,2,5,4,')
  expect(lines[2]).toBe('Day,2026-12-01,,,,')
  expect(lines[4]).toBe('Person,Ana,2,5,4,')
})

it('holds a name that a spreadsheet would run as text', () => {
  expect(cloudCsv(cloud, [{ name: '=HYPERLINK("x")', sessions: 1, hours: 1, planHours: 0, spentUsd: 2 }], null, null)).toContain(`"'=HYPERLINK(""x"")",1,1,0,2`)
})

it('has the pages made and who opened them, where the server counts that', () => {
  const file = artifactsCsv({ shared: 1, pages: 1, opens: 0, requests: 0, chats: 0, sessions: 0, readers: 0, reports: 0, audiences: [], authors: [], days: [], made: { pages: 3, versions: 9 }, views: [{ date: '2026-12-01', by: { member: 4, external: 0, public: 1 } }] }, (id) => id)
  expect(file).toContain('Total,Page versions,9')
  expect(file).toContain('"Views by day, member",2026-12-01,4')
})
