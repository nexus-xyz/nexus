// The little of XML that a workbook needs. Names are without their prefix: files of some apps have one on each.

export interface Node {
  name: string
  /** As written: most of them nobody asks for. */
  attributes: string
  inside: Node[]
  text: string
}

const NAMED: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" }
const plain = (text: string) =>
  text.includes('&')
    ? text.replace(/&(?:#x([0-9a-f]+)|#(\d+)|(\w+));/gi, (was: string, hex?: string, number?: string, name?: string) => {
        if (name) return NAMED[name] ?? was
        const code = hex ? parseInt(hex, 16) : Number(number)
        return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : ''
      })
    : text

/** Where the mark that begins at `at` ends. A `>` between quotes is not its end. */
function endOf(text: string, at: number): number {
  let quote = ''
  for (; at < text.length; at++) {
    const letter = text[at]!
    if (quote) quote = letter === quote ? '' : quote
    else if (letter === '"' || letter === "'") quote = letter
    else if (letter === '>') return at
  }
  return -1
}
export function readXml(text: string): Node {
  const top: Node = { name: '', attributes: '', inside: [], text: '' }
  const open = [top]
  let from = 0
  for (let at = text.indexOf('<'); at >= 0; at = text.indexOf('<', from)) {
    const here = open.at(-1)!
    if (at > from) here.text += plain(text.slice(from, at))
    const [begins, ends] = text.startsWith('<!--', at) ? [4, '-->'] : text.startsWith('<![CDATA[', at) ? [9, ']]>'] : [1, '>']
    const end = ends === '>' ? endOf(text, at) : text.indexOf(ends, at + begins)
    if (end < 0) break
    const mark = text.slice(at + begins, end)
    from = end + ends.length
    if (ends === ']]>') here.text += mark
    if (ends !== '>' || mark[0] === '?' || mark[0] === '!') continue
    if (mark[0] === '/') {
      if (open.length > 1) open.pop()
      continue
    }
    const empty = mark.endsWith('/')
    const name = /^[^\s/]*/.exec(mark)![0]
    const node: Node = { name: name.slice(name.indexOf(':') + 1), attributes: mark.slice(name.length, empty ? -1 : undefined), inside: [], text: '' }
    here.inside.push(node)
    if (!empty) open.push(node)
  }
  return top
}

/** `name` with or without a prefix. */
export function attribute(node: Node | undefined, name: string): string | undefined {
  if (!node?.attributes.includes(name)) return undefined
  const found = new RegExp(`(?:^|[\\s:])${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`).exec(node.attributes)
  return found ? plain(found[1] ?? found[2] ?? '') : undefined
}
export const numberIn = (node: Node | undefined, name: string): number | undefined => ((text) => (text === undefined || text === '' || Number.isNaN(Number(text)) ? undefined : Number(text)))(attribute(node, name))
export const child = (node: Node | undefined, ...names: string[]): Node | undefined => names.reduce<Node | undefined>((at, name) => at?.inside.find((one) => one.name === name), node)
export const children = (node: Node | undefined, name: string): Node[] => node?.inside.filter((one) => one.name === name) ?? []

export const xml = (text: string) => text.replace(/[&<>"]/g, (letter) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[letter]!)
