import { expect, test } from 'vitest'
import type { Row } from '@/models/sessions'
import { madeIn, mediaIn, picturesIn, step } from './made'

const wrote = (key: string, id: string, title?: string, state = 'done'): Row => ({ kind: 'tool', key, id: key, name: 'mcp__nexus__writePageVersion', input: {}, state: state as 'done', output: JSON.stringify({ page: { id, title } }), children: [] })

test('the pages of a session, the one written last first', () => {
  expect(madeIn([wrote('1', 'pag_a', 'A'), wrote('2', 'pag_b', 'B'), wrote('3', 'pag_a')])).toEqual([
    { id: 'pag_a', title: 'A', write: '3' },
    { id: 'pag_b', title: 'B', write: '2' },
  ])
})

test('a call that failed or still runs made nothing', () => {
  expect(madeIn([wrote('1', 'pag_a', 'A', 'failed'), wrote('2', 'pag_b', 'B', 'running')])).toEqual([])
})

test('the steps between versions stop at both ends, and the newest stays the newest', () => {
  expect(step(3, 3, -1)).toBe(2)
  expect(step(2, 3, 1)).toBe(0)
  expect(step(1, 3, -1)).toBeUndefined()
  expect(step(3, 3, 1)).toBeUndefined()
})

test('the pictures of a session, also those a sub-agent took, the newest first', () => {
  const took = (key: string, children: Row[] = [], data?: string): Row => ({ ...(wrote(key, key) as Extract<Row, { kind: 'tool' }>), images: [{ type: 'image/png', data }], children })
  expect(picturesIn([took('1', [], 'a'), took('2', [took('3', [], 'c')], 'b'), took('4')]).map(({ data }) => data)).toEqual(['c', 'b', 'a'])
})

test('what a sub-agent adds while it writes counts, when each draw makes new rows around the same ones', () => {
  const took = (key: string, children: Row[] = [], data?: string): Row => ({ ...(wrote(key, key) as Extract<Row, { kind: 'tool' }>), images: [{ type: 'image/png', data }], children })
  const said = (key: string, text: string): Row => ({ kind: 'text', key, text })
  const first = wrote('1', 'pag_a', 'A')
  const parent = took('2', [], 'b')
  expect([madeIn([first, parent]), picturesIn([first, parent]).map(({ data }) => data), mediaIn([first, parent]).pictures]).toEqual([
    [{ id: 'pag_a', title: 'A', write: '1' }], ['b'], [],
  ])
  const writing = { ...(parent as Extract<Row, { kind: 'tool' }>), children: [took('3', [], 'c')] }
  const answer = said('4', 'See ![shot](.nexus/artifacts/shot.png).')
  expect(picturesIn([first, writing]).map(({ data }) => data)).toEqual(['c', 'b'])
  expect(mediaIn([first, writing, answer]).pictures).toEqual(['.nexus/artifacts/shot.png'])
  expect(madeIn([first, writing, wrote('5', 'pag_a')])).toEqual([{ id: 'pag_a', title: 'A', write: '5' }])
})

test('the videos and pictures that answers link to, each once, the newest first', () => {
  const said = (key: string, text: string): Row => ({ kind: 'text', key, text })
  const rows = [
    said('1', 'See ![login](.nexus/artifacts/login.png), [flow](./.nexus/artifacts/flow.webm) and [notes](docs/a.png).'),
    said('2', '[Again](/home/sam/site/.nexus/artifacts/Final.MP4), [flow](.nexus/artifacts/flow.webm), `[no](.nexus/artifacts/no.mp4)`, [web](https://example.com/.nexus/artifacts/x.mp4)'),
  ]
  expect(mediaIn(rows)).toEqual({ pictures: ['.nexus/artifacts/login.png'], videos: ['.nexus/artifacts/flow.webm', '/home/sam/site/.nexus/artifacts/Final.MP4'] })
})
