import { describe, expect, it } from 'vitest'
import type { Row, ToolState } from '@/models/sessions'
import { fold } from './folds'

let next = 0
const tool = (name: string, state: ToolState = 'done'): Extract<Row, { kind: 'tool' }> => ({ kind: 'tool', key: `tool:${++next}`, id: String(next), name, input: {}, state, children: [] })
const say = (text: string): Row => ({ kind: 'text', key: `item:${++next}`, text })
const none = new Set<string>()
const drawn = (rows: Row[], open = none, busy = false, all = none) =>
  fold(rows, open, all, busy).map((item) => (item.kind === 'row' ? `${'  '.repeat(item.depth)}${item.row.kind === 'tool' ? item.row.name : item.row.kind}` : item.kind === 'head' ? `${'  '.repeat(item.depth)}[${item.label}${item.facts ? `; ${item.facts}` : ''}]` : item.kind === 'agents' ? `agents ${item.rows.length}` : `earlier ${item.count}`))

describe('work folds', () => {
  it('closes a card until the person opens it, also while it works, and leaves one call alone', () => {
    const rows = [say('a'), tool('Read'), tool('Bash', 'running')]
    // The command that runs is in the line under it all. Closed, a card says only what is done.
    expect(drawn(rows, none, true)).toEqual(['text', 'Read'])
    expect(drawn([...rows.slice(0, 2), tool('Read'), tool('Bash', 'running')], none, true)).toEqual(['text', '[Explored 2 files]'])
    expect(drawn(rows)).toEqual(['text', '[Explored a file, ran a command]'])
    expect(drawn(rows, new Set([`card:${rows[1]!.key}`]), true)).toEqual(['text', '[Explored a file, ran a command]', '  Read', '  Bash'])
    expect(drawn([say('a'), tool('Read'), say('b')])).toEqual(['text', 'Read', 'text'])
  })

  it('folds four routine steps beside an edit, and says what failed', () => {
    const rows = [tool('Read'), tool('Read'), tool('Bash', 'failed'), tool('Read'), tool('Edit'), tool('Read'), tool('Read')]
    const card = new Set([`card:${rows[0]!.key}`])
    expect(drawn(rows)).toEqual(['[Explored 5 files, ran a command, edited a file; 1 failed]'])
    expect(drawn(rows, card)).toEqual(['[Explored 5 files, ran a command, edited a file; 1 failed]', '  [Explored 3 files, ran a command; 4 steps · 1 failed]', '  Edit', '  Read', '  Read'])
    expect(drawn(rows, new Set([...card, `fold:${rows[0]!.key}`])).slice(1, 6)).toEqual(['  [Explored 3 files, ran a command; 4 steps · 1 failed]', '    Read', '    Read', '    Bash', '    Read'])
  })

  it('keeps sub-agents and plumbing out of the card', () => {
    expect(drawn([tool('Read'), tool('ToolSearch'), tool('Read'), tool('Task'), tool('Task')])).toEqual(['[Explored 2 files]', 'agents 2'])
    expect(drawn([tool('Task')])).toEqual(['Task'])
  })

  it('says the services by name, with their logos, and counts the other tools', () => {
    const head = (...names: string[]) => {
      const [item] = fold(names.map((name) => tool(name)), none, none, false)
      return item?.kind === 'head' ? [item.label, item.marks?.split('\n')] : undefined
    }
    const [linear, slack, github, notes] = ['mcp__linear__list_issues', 'mcp__claude_ai_Slack__slack_read_channel', 'mcp__github__get_file', 'mcp__notes__search']
    expect(head(linear, linear, linear)).toEqual(['Used Linear 3 times', ['Linear']])
    expect(head('Read', linear, 'Bash')).toEqual(['Explored a file, used Linear, ran a command', ['Linear']])
    expect(head(linear, slack, linear, 'load_skill')).toEqual(['Used Linear and Slack, used another tool', ['Linear', 'Slack']])
    expect(head(linear, slack, github, notes)).toEqual(['Used Linear, Slack and 2 more', ['Linear', 'Slack', 'GitHub']])
    expect(head('load_skill', 'web_search')).toEqual(['Used 2 tools', undefined])
  })

  it('shows forty steps of a long card', () => {
    const rows = Array.from({ length: 45 }, () => tool('Read'))
    const card = `card:${rows[0]!.key}`
    expect(drawn(rows, new Set([card]))).toHaveLength(42)
    expect(drawn(rows, new Set([card]))[1]).toBe('earlier 5')
    expect(drawn(rows, new Set([card]), false, new Set([card]))).toHaveLength(46)
  })
})
