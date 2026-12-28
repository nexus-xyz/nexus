import { expect, it } from 'vitest'
import { cleaned, placeOf } from './recording-rules'

const own = ['app://nexus/', 'file:///Users/ana/Apps/Nexus.app/app.asar']
/** As it is in the file. */
const clean = (event: object) => {
  const kept = cleaned(event as Record<string, unknown>, own)
  return kept && (JSON.parse(JSON.stringify(kept)) as Record<string, unknown>)
}

it('keeps when each piece of work was, and nothing of what it was about', () => {
  const event = { name: 'Layout', cat: 'devtools.timeline', ph: 'X', ts: 5, dur: 7, tdur: 6, pid: 1, tid: 2, args: { beginData: { dirtyObjects: 3, frame: 'F1', stackTrace: [{ url: 'app://nexus/a.js#/session/cs_1' }] }, data: { url: 'https://bank.example/ana', elementCount: 4, nodeName: 'DIV title="My plan"' } } }
  expect(clean(event)).toEqual({ name: 'Layout', cat: 'devtools.timeline', ph: 'X', ts: 5, dur: 7, tdur: 6, pid: 1, tid: 2, args: { dirtyObjects: 3, elementCount: 4 } })
  // A name that is no name of a piece of work.
  for (const name of ['https://bank.example', '/Users/ana/work', 'token "x"', 7]) expect(clean({ ...event, name })).toBeUndefined()
})

it('names functions of our own files, and none of a website in the Browser', () => {
  const node = (id: number, functionName: string, url: string) => ({ id, parent: 1, callFrame: { functionName, url, lineNumber: 1, columnNumber: 2, scriptId: 9 } })
  const got = clean({ name: 'ProfileChunk', ph: 'P', cat: 'v8', id: '0x1', ts: 1, pid: 1, tid: 2, args: { data: { timeDeltas: [1, 2], cpuProfile: { samples: [2, 3], nodes: [node(2, 'draw', 'app://nexus/assets/index-a1.js?x#/session/cs_1'), node(3, 'payAna', 'https://bank.example/pay.js'), node(4, '(garbage collector)', ''), node(5, 'start', 'file:///Users/ana/Apps/Nexus.app/app.asar/out/main/index.js')] } } } })
  const text = JSON.stringify(got)
  expect(text).toContain('"functionName":"draw","url":"index-a1.js"')
  expect(text).toContain('"functionName":"start","url":"index.js"')
  expect(text).toContain('(garbage collector)')
  expect(text).toContain('"functionName":"elsewhere","url":""')
  for (const word of ['payAna', 'bank', 'ana', 'cs_1', 'Users']) expect(text).not.toContain(word)
})

it('keeps the names of threads, and no other word about them', () => {
  expect(clean({ name: 'thread_name', ph: 'M', pid: 1, tid: 1, ts: 0, args: { name: 'CrRendererMain', more: 'x' } })).toEqual({ name: 'thread_name', ph: 'M', ts: 0, pid: 1, tid: 1, args: { name: 'CrRendererMain' } })
  expect(clean({ name: 'process_labels', ph: 'M', args: { labels: 'My session title' } })).toBeUndefined()
  expect(placeOf('app://nexus/a b"c.js', own)).toBeUndefined()
})
