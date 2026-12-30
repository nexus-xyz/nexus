import { LIMIT, pattern, type Hit } from './find'

export function codeWidth(text: string, inLine: boolean) {
  return inLine && text === '\n' ? 0 : text.length
}

// Line blocks leave gaps in the DOM text. Use the same offsets as the range endpoints.
export function drawnText(nodes: { node: Pick<Text, 'data'>; at: number }[]) {
  let text = ''
  for (const { node, at } of nodes) {
    if (text.length < at) text += '\n'
    text += node.data
  }
  return text
}

// The index can differ from the drawn words. Every drawn match stays, but it is paired with a hit
// only when the counts agree: never guess which one is missing.
export function drawnMatches(text: string, words: string, count: number) {
  const matches = []
  for (const match of text.matchAll(pattern(words))) {
    matches.push(match)
    if (matches.length === LIMIT) break
  }
  return { matches, paired: matches.length === count }
}

// Buttons and notices are the app's own words. A link or a file name in prose is a button too.
const UNSEARCHED = 'button:not(.selectable), [data-excerpt], [data-notice], .katex'
const BLOCK = 'p, li, h1, h2, h3, h4, h5, h6, td, th, pre, blockquote, div, .code-lines > span'

/** Adds the ranges of one drawn result. True when `current` is in it and has no place there. */
export function ranges(root: HTMLElement, hits: Hit[], words: string, current: Hit, add: (hit: Hit | undefined, range: Range) => void) {
  const here = hits.includes(current)
  // A component that cut its own text already shows this match.
  const excerpted = !!root.querySelector('[data-excerpt]:not([data-excerpt=find])')
  if (root.hasAttribute('data-output') && root.querySelector('iframe')) return here && !excerpted
  const prose = root.hasAttribute('data-prose')
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  const nodes: { node: Text; at: number }[] = []
  let at = 0
  let last: Element | null = null
  // Shiki draws one block per line, with no newline text between them. Prose blocks have none either.
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement!
    if (parent.closest(UNSEARCHED)) continue
    const line = parent.closest('.code-lines > span')
    const block = prose ? parent.closest(BLOCK) : line
    if (last && last !== block) at++
    last = block
    nodes.push({ node: node as Text, at })
    at += codeWidth(node.textContent!, !!line)
  }
  if (root.hasAttribute('data-tail')) {
    for (const part of nodes) part.at += hits[0]!.length - at
  }
  let i = 0
  function point(offset: number) {
    while (nodes[i] && nodes[i]!.at + nodes[i]!.node.length < offset) i++
    const part = nodes[i]
    if (part && part.at <= offset) return [part.node, offset - part.at] as const
  }
  function between(from: number, to: number) {
    const start = point(from)
    const end = point(to)
    if (!start || !end) return
    const range = new Range()
    range.setStart(...start)
    range.setEnd(...end)
    return range
  }
  let placed = false
  function place(hit: Hit | undefined, range: Range | undefined) {
    if (!range) return
    if (hit === current) placed = true
    add(hit, range)
  }
  if (prose) {
    const { matches, paired } = drawnMatches(drawnText(nodes), words, hits.length)
    for (const [index, match] of matches.entries()) place(paired ? hits[index] : undefined, between(match.index, match.index + match[0].length))
  } else {
    for (const hit of hits) place(hit, between(hit.start, hit.end))
  }
  if (!here || placed) return false
  const excerpt = root.querySelector('[data-excerpt]')?.firstChild
  if (excerpt) {
    const from = Math.min(100, current.start)
    const range = new Range()
    range.setStart(excerpt, from)
    range.setEnd(excerpt, Math.min(excerpt.textContent!.length, from + current.end - current.start))
    add(current, range)
  }
  return !excerpted
}

export function mark(scroll: HTMLElement, hits: Hit[], current: Hit, words: string, bare: (hit: Hit | undefined) => void) {
  const groups = new Map<string, Hit[]>()
  for (const hit of hits) {
    const key = hit.cell + ':' + hit.output
    if (!groups.has(key)) groups.set(key, [])
    groups.get(key)!.push(hit)
  }
  let moved = false
  let frame = 0
  let ring: HTMLElement | undefined
  function draw() {
    ring?.removeAttribute('data-notebook-current')
    ring = undefined
    const all = new Highlight()
    const here = new Highlight()
    for (const row of scroll.querySelectorAll<HTMLElement>('[role=listitem][data-index]')) {
      for (const root of row.querySelectorAll<HTMLElement>('[data-source], [data-output]')) {
        const group = groups.get(row.dataset.index + ':' + (root.dataset.output ?? '-1'))
        if (!group) continue
        const missing = ranges(root, group, words, current, (hit, range) => (hit === current ? here : all).add(range))
        if (!group.includes(current)) continue
        bare(missing ? current : undefined)
        const first = here.values().next().value
        const range = first instanceof Range ? first : undefined
        if (!range) {
          ring = root
          ring.setAttribute('data-notebook-current', '')
        }
        // An excerpt that is still on its way brings its own draw, with the range to scroll to.
        if (moved || (missing && !root.querySelector('[data-excerpt]'))) continue
        const box = range?.getBoundingClientRect() ?? root.getBoundingClientRect()
        const view = scroll.getBoundingClientRect()
        scroll.scrollTop += box.top - view.top - view.height / 2 + Math.min(box.height, view.height / 2) / 2
        const pre = range?.startContainer.parentElement?.closest('pre')
        if (pre) pre.scrollLeft += box.left - pre.getBoundingClientRect().left - pre.clientWidth / 2
        moved = true
      }
    }
    CSS.highlights.set('notebook-match', all)
    CSS.highlights.set('notebook-current', here)
  }
  // New virtual rows and late syntax colours both replace text nodes.
  const observer = new MutationObserver(() => {
    cancelAnimationFrame(frame)
    frame = requestAnimationFrame(draw)
  })
  observer.observe(scroll, { childList: true, subtree: true, characterData: true })
  frame = requestAnimationFrame(draw)
  return () => {
    ring?.removeAttribute('data-notebook-current')
    observer.disconnect()
    cancelAnimationFrame(frame)
    CSS.highlights.delete('notebook-match')
    CSS.highlights.delete('notebook-current')
  }
}
