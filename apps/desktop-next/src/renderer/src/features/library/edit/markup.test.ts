import { expect, it } from 'vitest'
import { between, canvasIn, type Edits, markupOf, put, tweaksIn, valueAt, withEdits, writesOf, type Write } from './markup'

const PAGE = `<!doctype html>
<style>:root { --gap: 24px; /* @tweak range 8 64 4 "Gap" */ --accent: #2f6feb; /* @tweak color */ --look: soft; /* @tweak choice soft|hard edge|none "Look" */ }</style>
<script>if (1 < 2) document.title = "<h1>no</h1>"</script>
<!-- <p>not here</p> -->
<section data-artboard="Start" data-width="400"><h1 title="a > b">  Tom &amp; Ann  </h1><p style="color: red; width: 80px">Two <b>words</b></p><button style='translate: 4px 8px'>Go</button></section>`
const at = (words: string, source = PAGE) => source.indexOf(words)
const done = (source: string, writes: readonly Write[]) => [...writes].sort((a, b) => b.from - a.from).reduce((text, { from, to, text: next }) => text.slice(0, from) + next + text.slice(to), source)
const write = (source: string, change: Parameters<typeof writesOf>[1]) => {
  const said = writesOf(markupOf(source), change)
  return 'writes' in said ? done(source, said.writes) : said.refused
}
const edits = (some: Partial<Edits>): Edits => ({ parts: [], moves: [], tweaks: {}, ...some })
const numberOf = (tag: string) => markupOf(PAGE).parts.findIndex((part) => part.tag === tag)

it('finds the parts that a person sees, and nothing in scripts and comments', () => {
  const { parts, tweaks } = markupOf(PAGE)
  expect(parts.map(({ tag, frame, text, shape }) => [tag, frame, text && PAGE.slice(text.from, text.to), shape.translate || shape.width])).toEqual([
    ['section', true, undefined, ''],
    ['h1', false, '  Tom &amp; Ann  ', ''],
    ['p', false, undefined, '80px'],
    ['b', false, 'words', ''],
    ['button', false, 'Go', '4px 8px'],
  ])
  expect([...tweaks].map(([name, { from, to }]) => [name, PAGE.slice(from, to)])).toEqual([
    ['--gap', '24px'],
    ['--accent', '#2f6feb'],
    ['--look', 'soft'],
  ])
  expect([PAGE, '<section data-slide="One"></section>', '<p>data-artboard=</p>', '<script>"<i data-artboard>"</script>'].map(canvasIn)).toEqual(['design', 'slides', undefined, undefined])
})

it('writes a text, a place and a tweak where they stand, and keeps the rest letter for letter', () => {
  expect(write(PAGE, { part: numberOf('h1'), tag: 'h1', text: 'You <3 & me' })).toBe(PAGE.replace('  Tom &amp; Ann  ', '  You &lt;3 &amp; me  '))
  expect(write(PAGE, { part: numberOf('h1'), tag: 'h1', shape: { translate: '8px -16px' } })).toBe(PAGE.replace('<h1 ', '<h1 style="translate: 8px -16px" '))
  expect(write(PAGE, { part: numberOf('p'), tag: 'p', shape: { width: '', height: '24px' } })).toBe(PAGE.replace('color: red; width: 80px', 'color: red; height: 24px'))
  expect(write(PAGE, { part: numberOf('button'), tag: 'button', shape: { translate: '' } })).toBe(PAGE.replace(" style='translate: 4px 8px'", ''))
  expect(write(PAGE, { tweak: '--look', value: 'hard edge' })).toBe(PAGE.replace('--look: soft', '--look: hard edge'))
})

it('refuses what the page has no place for, or does not allow', () => {
  const tag = 'h1'
  for (const change of [
    { part: numberOf('p'), tag: 'p', text: 'Flat' },
    { part: numberOf(tag), tag: 'h2', text: 'Other tag' },
    { part: 99, tag, text: 'None' },
    { part: numberOf('section'), tag: 'section', shape: { translate: '8px' } },
    { part: numberOf(tag), tag, shape: { translate: '8px; background: url(//x)' } },
    { tweak: '--gap', value: '65px' },
    { tweak: '--gap', value: '10em' },
    { tweak: '--accent', value: 'red' },
    { tweak: '--look', value: 'edge' },
    { tweak: '--none', value: '1px' },
  ])
    expect(write(PAGE, change), JSON.stringify(change)).toMatch(/^(This|A board's) .*\.$/)
  expect(markupOf('<p style=color:red>a</p><p style="a:b" style="c:d">b</p>').parts.map(({ style }) => style)).toEqual([undefined, undefined])
  expect(tweaksIn('--a: 1px; /* @tweak range 5 1 */ --b: x; /* @tweak toggle x */ --c: 1px; /* @tweak size */')).toEqual([])
})

it('shows another source on the same canvas when only its parts differ', () => {
  const before = markupOf(PAGE)
  const after = PAGE.replace('Tom &amp; Ann', 'Ann').replace('--gap: 24px', '--gap: 32px').replace('<button style=\'translate: 4px 8px\'', '<button')
  expect(between(before, markupOf(after))).toEqual({ parts: [{ part: 1, text: '  Ann  ' }, { part: 4, shape: { translate: '', width: '', height: '' } }], tweaks: { '--gap': '32px' } })
  expect(between(before, markupOf(PAGE.replace('Two <b>', 'Three <b>')))).toBeUndefined()
  expect(between(before, before)).toEqual({ parts: [], tweaks: {} })
})

it('puts a whole value back under the name that everybody in the draft has for it', () => {
  const markup = markupOf(PAGE)
  const { writes } = writesOf(markup, { part: 1, tag: 'h1', text: 'Ann' }) as { writes: Write[] }
  expect(writes[0]).toMatchObject({ key: `${markup.key}:1.text`, value: '  Ann  ' })
  const mixed = markupOf(PAGE.replace('Tom &amp; Ann', 'AnnBob'))
  expect(mixed.key).toBe(markup.key)
  expect(done(mixed.source, put(mixed, writes[0]!.key, '  Ann  '))).toBe(done(PAGE, writes))
  expect(valueAt(markupOf('<p>other</p>'), writes[0]!.key)).toBeUndefined()
})

it('writes all edits since the page loaded, and leaves out what changed under them', () => {
  const said = withEdits(
    PAGE,
    edits({
      parts: [
        { at: at('<h1 title'), tag: 'h1', text: { from: 'Tom & Ann', to: 'Us' }, shape: { translate: '8px 0px' } },
        { at: at('<b>'), tag: 'b', text: { from: 'letters', to: 'x' } },
      ],
      tweaks: { '--gap': '8px' },
    }),
  )
  expect(said.source).toBe(PAGE.replace('<h1 title="a > b">  Tom &amp; Ann  ', '<h1 style="translate: 8px 0px" title="a > b">  Us  ').replace('24px', '8px'))
  expect(said.refused).toBe('This text changed since you opened the page.')
})

const DECK = `<main>
  <section data-slide="A"><h1>A</h1></section>
  <!-- between -->
  <section data-slide="B"><section data-slide="in B">b</section></section>
  <section data-slide="C">C</section>
</main><div><section data-slide="D">D</section></div>`
const slide = (name: string) => DECK.indexOf(`<section data-slide="${name}"`)
const order = (source: string) => [...source.matchAll(/data-slide="(\w)"/g)].map((match) => match[1]).join('')

it('moves slides over a long run of comments', () => {
  const [a, b] = ['<section data-slide="A"></section>', '<section data-slide="B"></section>']
  const notes = '<!-- a --> '.repeat(20_000)
  const moves = [{ slide: a.length + notes.length, before: 0 }]
  expect(withEdits(a + notes + b, edits({ moves })).source).toBe(b + notes + a)
  const open = `${a}${'<!-->'.repeat(200)}<p></p>${b}`
  expect(withEdits(open, edits({ moves: [{ slide: open.length - b.length, before: 0 }] })).refused).toMatch(/can't move/)
})
it('moves slides that stand side by side, whole', () => {
  const moved = (...moves: Edits['moves']) => withEdits(DECK, edits({ moves }))
  const first = moved({ slide: slide('C'), before: slide('A') })
  expect(order(first.source)).toBe('CABD')
  expect(first.source).toContain('</section>\n  <!-- between -->\n')
  expect(first.source).toContain('<section data-slide="B"><section data-slide="in B">b</section></section>')
  expect(order(moved({ slide: slide('A'), before: null }).source)).toBe('BCAD')
  expect(order(moved({ slide: slide('A'), before: null }, { slide: slide('A'), before: slide('B') }).source)).toBe('ABCD')
  for (const move of [{ slide: slide('D'), before: slide('A') }, { slide: 3, before: null }, { slide: slide('in B'), before: slide('A') }]) expect(moved(move)).toEqual({ source: DECK, refused: "This slide can't move there." })
})

it('writes in a slide that moved', () => {
  const said = withEdits(DECK, edits({ parts: [{ at: at('<h1', DECK), tag: 'h1', text: { from: 'A', to: 'Start' } }], moves: [{ slide: slide('A'), before: null }] }))
  expect(order(said.source)).toBe('BCAD')
  expect(said.source).toContain('<section data-slide="A"><h1>Start</h1></section>')
})
