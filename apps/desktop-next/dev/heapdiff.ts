import { readFileSync } from 'node:fs'

// `npx tsx dev/heapdiff.ts early.heapsnapshot late.heapsnapshot [kind]`: what there is more of in the later one, by kind
// and name. With a part of a name as `kind`, also what holds some of the new ones, up to the root.

interface Snapshot {
  snapshot: { meta: { node_fields: string[]; node_types: [string[]]; edge_fields: string[]; edge_types: [string[]] } }
  nodes: number[]
  edges: number[]
  strings: string[]
}

function read(file: string) {
  const { snapshot, nodes, edges, strings } = JSON.parse(readFileSync(file, 'utf8')) as Snapshot
  const { node_fields: fields, node_types: [types], edge_fields, edge_types: [edgeTypes] } = snapshot.meta
  const size = fields.length
  const at = (name: string) => fields.indexOf(name)
  const [type, name, id, self, count] = ['type', 'name', 'id', 'self_size', 'edge_count'].map(at) as [number, number, number, number, number]
  const label = (node: number) => {
    const kind = types[nodes[node + type]!]!
    const text = kind === 'string' || kind === 'concatenated string' || kind === 'sliced string' ? '' : strings[nodes[node + name]!]!.slice(0, 120)
    return `${kind} ${text}`
  }
  return { nodes, edges, strings, size, id, self, count, label, edgeSize: edge_fields.length, edge_fields, edgeTypes }
}

const [first, second, kind] = process.argv.slice(2)
const early = read(first!)
const late = read(second!)

function totals(of: ReturnType<typeof read>) {
  const all = new Map<string, { n: number; bytes: number }>()
  for (let node = 0; node < of.nodes.length; node += of.size) {
    const key = of.label(node)
    const one = all.get(key) ?? { n: 0, bytes: 0 }
    one.n++
    one.bytes += of.nodes[node + of.self]!
    all.set(key, one)
  }
  return all
}
const was = totals(early)
const is = totals(late)
const grown = [...is].map(([key, { n, bytes }]) => ({ key, more: n - (was.get(key)?.n ?? 0), kb: Math.round((bytes - (was.get(key)?.bytes ?? 0)) / 1024) }))
const sum = (all: Map<string, { bytes: number }>) => Math.round([...all.values()].reduce((sum, one) => sum + one.bytes, 0) / 1e5) / 10
console.log(`self size: ${sum(was)} MB, then ${sum(is)} MB`)
console.log('\nMost bytes more:')
for (const one of [...grown].sort((a, b) => b.kb - a.kb).slice(0, 25)) console.log(`${String(one.kb).padStart(8)} KB ${String(one.more).padStart(8)}  ${one.key}`)
console.log('\nMost objects more:')
for (const one of [...grown].sort((a, b) => b.more - a.more).slice(0, 25)) console.log(`${String(one.more).padStart(8)} ${String(one.kb).padStart(8)} KB  ${one.key}`)

if (kind) {
  const { nodes, edges, strings, size, id, count, edgeSize, edge_fields, edgeTypes, label } = late
  const old = new Set<number>()
  for (let node = 0; node < early.nodes.length; node += early.size) old.add(early.nodes[node + early.id]!)
  // The shortest way from the root to each node, past weak edges.
  const [etype, ename, to] = ['type', 'name_or_index', 'to_node'].map((name) => edge_fields.indexOf(name)) as [number, number, number]
  const first = new Int32Array(nodes.length / size)
  for (let node = 0, edge = 0; node < nodes.length; node += size) {
    first[node / size] = edge
    edge += nodes[node + count]! * edgeSize
  }
  const from = new Int32Array(nodes.length / size).fill(-1)
  const by = new Int32Array(nodes.length / size)
  const queue = [0]
  from[0] = 0
  for (let at = 0; at < queue.length; at++) {
    const node = queue[at]!
    for (let edge = first[node]!, end = edge + nodes[node * size + count]! * edgeSize; edge < end; edge += edgeSize) {
      const next = edges[edge + to]! / size
      if (from[next] !== -1 || edgeTypes[edges[edge + etype]!] === 'weak') continue
      from[next] = node
      by[next] = edge
      queue.push(next)
    }
  }
  const ways = new Map<string, number>()
  for (let node = 0; node < nodes.length / size; node++) {
    if (old.has(nodes[node * size + id]!) || !label(node * size).includes(kind) || from[node] === -1) continue
    const way: string[] = []
    for (let one = node; one && way.length < 14; one = from[one]!) {
      const edge = by[one]!
      const type = edgeTypes[edges[edge + etype]!]!
      const name = type === 'element' || type === 'hidden' ? `[]` : strings[edges[edge + ename]!]
      way.push(`.${name} of ${label(from[one]! * size).slice(0, 60)}`)
    }
    const key = way.join('\n      ')
    ways.set(key, (ways.get(key) ?? 0) + 1)
  }
  console.log(`\nWho holds new "${kind}":`)
  for (const [way, n] of [...ways].sort((a, b) => b[1] - a[1]).slice(0, 8)) console.log(`\n${n} x\n      ${way}`)
}
