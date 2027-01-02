import { expect, it } from 'vitest'
import type { Row } from '@/models/sessions'
import { serversIn } from './servers'

const tool = (output: string, children: Row[] = []): Row => ({ kind: 'tool', key: output, id: output, name: 'Bash', input: { command: 'npm run dev' }, state: 'done', output, children })
const text = (words: string): Row => ({ kind: 'text', key: words, text: words })

it('finds the servers that the agent started, newest first', () => {
  expect(serversIn([tool('ready on http://0.0.0.0:3000/'), text('It runs on **http://localhost:5173/app**.'), tool('Local: http://127.0.0.1:8080, Network: http://192.168.1.4:8080')])).toEqual(['http://localhost:8080', 'http://localhost:5173/app', 'http://localhost:3000'])
})
it('names each one once, and finds those of sub-agents', () => {
  expect(serversIn([tool('http://localhost:1'), tool('done', [tool('http://127.0.0.1:1/'), text('see (http://localhost:2/a?b=c)')])])).toEqual(['http://localhost:2/a?b=c', 'http://localhost:1'])
})
it('finds what a sub-agent writes while it writes, when each draw makes new rows around the same ones', () => {
  const started = tool('http://localhost:1')
  const parent = tool('done', [text('starting')])
  expect(serversIn([started, parent])).toEqual(['http://localhost:1'])
  const writing = { ...parent, children: [...(parent.kind === 'tool' ? parent.children : []), text('on http://localhost:2')] } as Row
  expect(serversIn([started, writing])).toEqual(['http://localhost:2', 'http://localhost:1'])
  expect(serversIn([started, parent])).toEqual(['http://localhost:1'])
})
it('does not read what the person wrote, or other hosts', () => {
  expect(serversIn([{ kind: 'user', key: 'u', text: 'open http://localhost:9', images: [] }, text('https://example.com and http://localhost.example.com:3')])).toEqual([])
})
