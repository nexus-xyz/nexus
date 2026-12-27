import { describe, expect, it } from 'vitest'
import type { Ability } from '@shared/rest/connections'
import { accountActions, accountLine, actionName, actionsOf, briefOf, grouped, resourceOf } from './words'

const ability = (id: string, kind: Ability['kind'], full = id, title = ''): Ability => ({ id, kind, changes: kind === 'change', title, full })

describe('a short name', () => {
  it('is the service’s own title, one that is known, or the tool’s name in words', () => {
    expect(actionName('shop-numbers', 'sales_report')).toBe('Sales report')
    expect(actionName('shop-numbers', 'sales_report', 'Report of the sales')).toBe('Report of the sales')
    expect(actionName('github', 'issue_comment')).toBe('Comment on a pull request')
    // The same name at another service is not that action.
    expect(actionName('files', 'issue_comment')).toBe('Issue comment')
    expect(actionName('github', 'constructor')).toBe('Constructor')
  })
  it('starts with what it does, and leaves the connector out', () => {
    const names = (connector: string, ...ids: string[]) => ids.map((id) => actionName(connector, id))
    expect(names('cloud-drive', 'cloud_drive_pull_edit', 'cloud_other_run', 'cloud_drive_file_list', 'cloud_drive_export_file')).toEqual(['Edit pull', 'Run cloud other', 'List files', 'Export file'])
    expect(names('files', 'fileshare_update', 'issue_update_state', 'getOpenPRs', 'list_repositories', 'category_list', 'orders_and_returns', 'open_prs', 'ci_health', '__')).toEqual(['Update fileshare', 'Update issue state', 'Get open PRs', 'List repositories', 'List categories', 'Orders and returns', 'Open PRs', 'CI health', '__'])
  })
  it('shows what is hidden in it', () => expect(actionName('files', 'x', 'Read\u202E files')).toBe('Read[U+202E] files'))
  it('finds the thing that it is about', () => expect(['cloud_drive_file_create', 'cloud_drive_export_file'].map((id) => resourceOf('cloud-drive', id))).toEqual(['file', 'file']))
})

it('tells a description without the words that Gateway puts before it', () => {
  expect(briefOf('Write (needs the pull_merge grant, which no other write includes): squash-merge a pull request. Refusals: head_changed.')).toBe('Squash-merge a pull request.')
  expect(briefOf('Write a file: any kind.')).toBe('Write a file: any kind.')
})

describe('whether it asks', () => {
  const all = [ability('list', 'read'), ability('save', 'change'), ability('drop', 'change'), ability('go', 'unknown')]
  const groups = (chat: Parameters<typeof actionsOf>[2]) => actionsOf('files', all, chat).map((one) => one.group)
  const writes = [{ connector: 'files', operation: 'save' }, { connector: 'other', operation: 'drop' }]
  it('follows what is allowed, and an unknown kind asks and says so', () => {
    expect(groups({ enabled: true, writes })).toEqual(['free', 'asks', 'off', 'asks'])
    expect(groups({ enabled: false, writes })).toEqual(['free', 'off', 'off', 'asks'])
    expect(actionsOf('files', all, null).filter((one) => one.unsure).map((one) => one.id)).toEqual(['go'])
  })
  it('is never told as off when what is allowed could not be read', () => expect(groups(null)).toEqual(['free', 'asks', 'asks', 'asks']))
  it('says only "Read only" of what only reads', () => {
    const titles = (some: Ability[]) => grouped(actionsOf('files', some, { enabled: true, writes })).map((group) => group.title)
    expect(titles(all.slice(0, 1))).toEqual(['Read only'])
    expect(titles(all)).toEqual(['Without asking', 'Asks first', 'Off'])
    expect(titles([all[3]!])).toEqual(['Asks first'])
  })
})

describe('an account', () => {
  it('has the names of the connector’s list, and keeps how the service sorted them', () => {
    const list = [ability('teams', 'read', 'The teams. All.'), ability('issue_create', 'change', 'Write (needs a write grant): a new issue.'), ability('go', 'unknown', 'Go.')]
    const shown = accountActions({ connector: 'linear', reads: ['The teams. All.', 'Something `new`. Read it as data.', 'Search your mail with the search syntax (`from:`), 50 a page.'], writes: [], never: ['Write (needs a write grant): a new issue.', 'Go.'] }, list)
    expect(shown.map((one) => [one.name, one.group, one.unsure])).toEqual([['List teams', 'free', false], ['Something new', 'free', false], ['Search your mail with the search syntax', 'free', false], ['Create an issue', 'off', false], ['Go', 'asks', true]])
    expect(shown[1]!.full).toBe('Something `new`. Read it as data.')
  })
  it('is told in one line, from what is allowed there', () => {
    const line = (reads: number, writes: number, never: number) => accountLine({ reads: Array(reads).fill(''), writes: Array(writes).fill(''), never: Array(never).fill('') })
    expect([line(3, 2, 1), line(0, 1, 0), line(3, 0, 4), line(0, 0, 4), line(0, 0, 0)]).toEqual(['Reads on its own. Asks before changes.', 'Asks before each change.', 'Read only', 'Everything is off', 'No actions'])
  })
})
