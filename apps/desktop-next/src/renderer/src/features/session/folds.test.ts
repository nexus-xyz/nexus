import { describe, expect, it } from 'vitest'
import type { Row, ToolState } from '@/models/sessions'
import { toolWords } from '@/lib/toolWords'
import { fold, type Item, type StepRow, stepsOf, withThoughts } from './folds'

let next = 0
const tool = (name: string, state: ToolState = 'done', input: Record<string, unknown> = {}): Extract<Row, { kind: 'tool' }> => ({ kind: 'tool', key: `tool:${++next}`, id: String(next), name, input, state, children: [] })
const say = (text: string): Row => ({ kind: 'text', key: `item:${++next}`, text })
const thought = (streaming = false): StepRow => ({ kind: 'thinking', key: `item:${++next}`, text: 'Hm', streaming }) as StepRow
const none = { open: new Set<string>(), shut: new Set<string>(), all: new Set<string>() }
const read = (item: Item) => (item.kind === 'row' ? item.row.kind : item.kind === 'agents' ? `agents ${item.rows.length}` : `${item.open ? 'open' : 'shut'} ${item.rows.length - item.from}/${item.rows.length} ${item.label}`)
const drawn = (rows: Row[], busy = false, opened = none) => fold(rows, opened, busy).map(read)
const cardOf = (rows: Row[], busy = false, opened = none) => {
  const [card] = fold(rows, opened, busy)
  if (card?.kind !== 'steps') throw new Error('no card')
  return card
}

describe('the cards of steps', () => {
  it('is open while the agent is at it, and folds when the answer starts', () => {
    const rows = [say('a'), tool('Read'), tool('Bash', 'running')]
    expect(drawn(rows, true)).toEqual(['text', 'open 2/2 Exploring a file, running a command'])
    expect(drawn([...rows.slice(0, 2), tool('Bash'), say('b')], true)).toEqual(['text', 'shut 2/2 Explored a file, ran a command', 'text'])
    expect(drawn(rows.slice(0, 2))).toEqual(['text', 'shut 1/1 Read'])
  })

  it('says the same when it folds again, and anew once a step or the agent moves on', () => {
    const read = tool('Read')
    const rows = [say('a'), read, tool('Bash', 'running')]
    expect(fold([...rows], none, true)).toEqual(fold(rows, none, true))
    // The same first step, with the command now done, and then with the agent gone on.
    const done = [say('a'), read, tool('Bash')]
    expect(cardOf(done.slice(1), true).label).toBe('Exploring a file, running a command')
    expect(cardOf([...done.slice(1), say('b')], true).label).toBe('Explored a file, ran a command')
    expect(cardOf([read, tool('Bash', 'failed', { command: 'npm test' })], false).failed).toBe(1)
  })

  it('keeps what the person said of it', () => {
    const rows = [tool('Read'), tool('Bash')]
    const key = new Set([`card:${rows[0]!.key}`])
    expect(cardOf(rows, true, { ...none, shut: key }).open).toBe(false)
    expect(cardOf(rows, false, { ...none, open: key }).open).toBe(true)
  })

  it('stays the one the agent is at when a message comes in meanwhile', () => {
    expect(cardOf([tool('Read'), tool('Bash'), { kind: 'user', key: 'u', text: 'Also this', midTurn: true } as Row], true).live).toBe(true)
  })

  it('takes a thought that streams as its last step', () => {
    const rows = [tool('Read'), tool('Read')]
    expect(withThoughts(fold(rows, none, true), [thought(true)], none).map(read)).toEqual(['open 3/3 Exploring 2 files'])
    expect(withThoughts([], [thought(true)], none).map(read)).toEqual(['open 1/1 Thought'])
  })

  it('shows the last steps of a long card, and never hides one that runs', () => {
    const rows = Array.from({ length: 45 }, () => tool('Read'))
    expect(cardOf(rows, true).from).toBe(37)
    expect(cardOf(rows, true, { ...none, all: new Set([`card:${rows[0]!.key}`]) }).from).toBe(0)
    expect(cardOf([...rows.slice(0, 20), tool('Bash', 'running'), ...rows.slice(20)], true).from).toBe(20)
    // The line that brings one back would take the room of that one.
    expect(cardOf(rows.slice(0, 9), true).from).toBe(0)
  })

  it('keeps sub-agents and plumbing out', () => {
    expect(drawn([tool('Read'), tool('ToolSearch'), tool('Read'), tool('Task'), tool('Task')])).toEqual(['shut 2/2 Explored 2 files', 'agents 2'])
    // A sub-agent alone is a card of its own, running or not.
    expect(drawn([tool('Read'), tool('Task', 'running')], true)).toEqual(['shut 1/1 Read', 'tool'])
  })
})

describe('the header', () => {
  const [linear, slack, github] = ['mcp__linear__list_issues', 'mcp__claude_ai_Slack__slack_read_channel', 'mcp__github__get_file']
  const head = (...names: string[]) => cardOf(names.map((name) => tool(name))).label

  it('says what the steps did, and counts them once they are too many kinds', () => {
    expect(head(linear, linear, linear)).toBe('Used Linear 3 times')
    expect(head('Read', linear, 'Bash')).toBe('Explored a file, ran a command, used Linear')
    expect(head(linear, slack)).toBe('Used Linear and Slack')
    expect(head(linear, slack, github, 'Bash')).toBe('Used 4 tools')
    expect(cardOf([tool(linear), tool(slack), tool(github), tool('Bash', 'running')], true).label).toBe('Using 4 tools')
  })

  it('has words for a plan at work', () => {
    expect(cardOf([tool('ExitPlanMode', 'running')], true).label).toBe(toolWords('ExitPlanMode').now)
    // Written twice, and both are over.
    expect(stepsOf([tool('ExitPlanMode'), tool('ExitPlanMode')], none, false).label).toBe(toolWords('ExitPlanMode').done)
  })

  it('does not count what Nexus does for itself, unless there is nothing else', () => {
    const name = tool('mcp__nexus_app__do_app_action', 'done', { id: 'session.rename' })
    expect(cardOf([name, tool('Read'), tool('Read')])).toMatchObject({ label: 'Explored 2 files', marks: 'read' })
    expect(cardOf([name, tool('mcp__nexus_app__memory_search')]).label).toBe('Named the session, searched memory')
  })

  it('shows each mark once, four at most, and a service before a kind of work', () => {
    expect(cardOf([linear, 'Bash', linear, 'Read', 'Edit', slack, github].map((name) => tool(name))).marks.split('\n')).toEqual(['@Linear', 'command', '@Slack', '@GitHub'])
  })

  it('says when a call waits for the person', () => {
    expect(cardOf([tool('Read'), tool('Bash', 'waiting')], true).label).toBe('Waiting for approval')
  })

  it('counts what failed, and is alarmed only by what an agent does not work around by itself', () => {
    expect(cardOf([tool('Read'), tool('Bash', 'failed')])).toMatchObject({ failed: 1, bad: false })
    expect(cardOf([tool('Read'), tool(linear, 'failed')])).toMatchObject({ failed: 1, bad: true })
  })
})
