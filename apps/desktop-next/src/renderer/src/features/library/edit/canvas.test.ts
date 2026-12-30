import { afterEach, expect, it } from 'vitest'
import { type Canvas, type Editor, type Hands, ListedCanvas, LiveCanvas } from './canvas'
import type { FromCanvas } from './canvasSays'
import { type Draft, shaOf } from './draft'
import { type Edits, markupOf, type Shape } from './markup'
import { quiet, Server } from './testServer'

const PAGE = '<style>:root { --gap: 24px; /* @tweak range 8 64 */ }</style><section data-artboard="A"><h1>Title</h1><p style="color: red">Words</p></section>'
const nothing: Edits = { parts: [], moves: [], tweaks: {} }

/** A design's canvas, as the pages host makes it: its parts by their place in the source it was made from. */
class Page implements Canvas {
  on = false
  seq = 0
  ack = 0
  readonly parts = new Map<number, { tag: string; text?: string; shape: Partial<Shape> }>()
  readonly tweaks: Record<string, string> = {}
  constructor(
    readonly made: string,
    readonly source?: string,
    readonly version?: number,
  ) {
    const markup = markupOf(made)
    for (const { at, tag, text, shape } of markup.parts) this.parts.set(at, { tag, text: text && made.slice(text.from, text.to), shape })
    for (const [name, { from, to }] of markup.tweaks) this.tweaks[name] = made.slice(from, to)
  }
  send(message: object) {
    const said = message as { type: string; on: boolean; ack: number; parts: { at: number; text?: string; shape?: Shape }[]; tweaks: Record<string, string> }
    if (said.type === 'live') return void (this.on = said.on)
    this.ack = said.ack
    for (const { at, text, shape } of said.parts) Object.assign(this.parts.get(at)!, text !== undefined && { text }, shape && { shape })
    Object.assign(this.tweaks, said.tweaks)
  }
  place = (tag: string) => [...this.parts].find(([, part]) => part.tag === tag)![0]
  change = (tag: string, what: { text?: string; shape?: Partial<Shape> }): FromCanvas => {
    const at = this.place(tag)
    const part = this.parts.get(at)!
    Object.assign(part, what.text !== undefined && { text: what.text }, what.shape && { shape: { ...part.shape, ...what.shape } })
    return { type: 'change', seq: ++this.seq, parts: [{ at, tag, ...what }], tweaks: {} }
  }
  words = () => [...this.parts.values()].flatMap(({ text }) => text ?? [])
}

const all: Editor[] = []
afterEach(() => all.splice(0).forEach((one) => one.stop()))

/** One person's window: the frame loads what the editor asks for. */
async function person(server: Server, Kind: new (hands: Hands, still?: number) => Editor, already = nothing) {
  const draft = await server.edit({ flush: 1, pause: 8, preview: 1 })
  const texts = new Map<string, string>()
  const state = { acted: true, loads: [] as (number | undefined)[] }
  let page!: Page
  const show = async (source: string, version?: number, first = nothing) => {
    page = new Page(source, Kind === LiveCanvas ? await shaOf(source) : undefined, version)
    await editor.shows(page, () => first)
  }
  const editor: Editor = new Kind(
    {
      draft,
      textOf: (sha) => texts.get(sha),
      source: async (version) => server.versions[version - 1]!,
      load: (version) => {
        state.loads.push(version)
        void show(version ? server.versions[version - 1]! : (server.previews.at(-1)?.content ?? server.versions.at(-1)!), version)
      },
      acted: () => state.acted,
      changed: () => {},
    },
    20,
  )
  all.push(editor)
  await show(server.versions.at(-1)!, server.versions.length, already)
  return { draft, editor, state, texts, page: () => page, does: (said: FromCanvas) => editor.hears(page, said) }
}
const soon = (ms = 40) => new Promise((go) => setTimeout(go, ms))
async function met(server: Server, ...drafts: Draft[]) {
  await quiet(server, ...drafts)
  await soon()
  await quiet(server, ...drafts)
}

it('has one design for two people, and loads it again for neither', async () => {
  const server = new Server([PAGE])
  const [ana, ben] = [await person(server, LiveCanvas), await person(server, LiveCanvas)]
  expect(ana.page().on).toBe(true)
  ana.does(ana.page().change('h1', { text: 'Hello' }))
  ben.does(ben.page().change('p', { shape: { translate: '8px 0px' } }))
  ben.does({ type: 'change', seq: 9, parts: [], tweaks: { '--gap': '32px' } })
  await met(server, ana.draft, ben.draft)
  const now = PAGE.replace('Title', 'Hello').replace('color: red', 'color: red; translate: 8px 0px').replace('24px', '32px')
  for (const { draft, page, state } of [ana, ben]) {
    expect(draft.text).toBe(now)
    expect(page().words()).toEqual(['Hello', 'Words'])
    expect(page().parts.get(page().place('p'))!.shape.translate).toBe('8px 0px')
    expect(page().tweaks).toEqual({ '--gap': '32px' })
    expect(state.loads).toEqual([])
  }
  expect(ben.page().ack).toBe(9)
})

it('keeps one whole value when two change one part at one moment', async () => {
  const server = new Server([PAGE])
  const [ana, ben] = [await person(server, LiveCanvas), await person(server, LiveCanvas)]
  ana.does(ana.page().change('h1', { text: 'Morning' }))
  ben.does(ben.page().change('h1', { text: 'Evening' }))
  await met(server, ana.draft, ben.draft)
  expect(ana.draft.text).toBe(ben.draft.text)
  const [one] = ana.page().words()
  expect(['Morning', 'Evening']).toContain(one)
  expect(ben.page().words()).toEqual([one, 'Words'])
})

it('takes back what the page did by itself, and what does not fit', async () => {
  const server = new Server([PAGE])
  const { draft, editor, state, page, does } = await person(server, LiveCanvas)
  state.acted = false
  does(page().change('h1', { text: 'Buy now' }))
  expect(editor.note).toMatch(/by itself|itself/)
  await soon()
  expect(page().words()).toEqual(['Title', 'Words'])
  state.acted = true
  does(page().change('h1', { shape: { translate: '9em' } }))
  does({ type: 'change', seq: 20, parts: [], tweaks: { '--gap': '500px' } })
  await soon()
  expect(draft.text).toBe(PAGE)
  expect(page().parts.get(page().place('h1'))!.shape.translate).toBe('')
  expect(editor.note).toBe("This setting can't have that value.")
  does(page().change('h1', { text: 'Mine' }))
  expect(editor.note).toBeUndefined()
})

it('loads again when somebody adds a part, and goes on from there', async () => {
  const server = new Server([PAGE])
  const [ana, ben] = [await person(server, LiveCanvas), await person(server, LiveCanvas)]
  ben.draft.type(PAGE.replace('</section>', '<button>Go</button></section>'))
  await soon(5)
  const early = ana.page().change('h1', { text: 'Too early' })
  ana.does(early)
  await met(server, ana.draft, ben.draft)
  // The new page is there before the editor has read it: only then is it live.
  await expect.poll(() => ana.page().on && ben.page().on && ana.page().words()).toEqual(['Title', 'Words', 'Go'])
  expect(ana.state.loads.length).toBeGreaterThan(0)
  ana.does(ana.page().change('button', { text: 'Start' }))
  await met(server, ana.draft, ben.draft)
  expect(ben.draft.text).toContain('<button>Start</button>')
  expect(ben.page().words()).toEqual(['Title', 'Words', 'Start'])
})

it('gives up on a canvas of a text that nobody here knows', async () => {
  const server = new Server([PAGE])
  const { editor, state } = await person(server, LiveCanvas)
  for (let n = 0; n < 5; n++) await editor.shows({ send: () => {}, source: `${n}`.repeat(64) })
  await soon()
  expect(state.loads.length).toBeLessThanOrEqual(3)
  await editor.shows({ send: () => {}, source: 'f'.repeat(64) })
})

it('has what a person changed before anybody listened', async () => {
  for (const Kind of [LiveCanvas, ListedCanvas]) {
    const server = new Server([PAGE])
    const first = { ...nothing, parts: [{ at: PAGE.indexOf('<h1'), tag: 'h1', text: { from: 'Title', to: 'First' } }] }
    const { draft, state } = await person(server, Kind, first)
    await met(server, draft)
    expect(server.versions).toEqual([PAGE, PAGE.replace('Title', 'First')])
    expect(state.loads).toEqual([])
  }
})

const DECK = '<section data-slide="A"><h1>One</h1></section><section data-slide="B"><h2>Two</h2></section>'
const edit = (tag: string, from: string, to: string) => ({ at: DECK.indexOf(`<${tag}`), tag, text: { from, to } })

it('saves all changes of a deck, also one that is taken back, and does not load it again for them', async () => {
  const server = new Server([DECK])
  const { draft, state, does } = await person(server, ListedCanvas)
  does({ type: 'edits', parts: [edit('h1', 'One', 'Uno')], moves: [] })
  does({ type: 'edits', parts: [edit('h1', 'One', 'Uno')], moves: [{ slide: DECK.indexOf('<section data-slide="B"'), before: 0 }] })
  await met(server, draft)
  expect(server.versions.at(-1)).toBe('<section data-slide="B"><h2>Two</h2></section><section data-slide="A"><h1>Uno</h1></section>')
  does({ type: 'edits', parts: [], moves: [] })
  await met(server, draft)
  expect(server.versions.at(-1)).toBe(DECK)
  expect(state.loads).toEqual([])
})

it('keeps what two people change in a deck, and shows each the other when it is saved', async () => {
  const server = new Server([DECK])
  const [ana, ben] = [await person(server, ListedCanvas), await person(server, ListedCanvas)]
  ana.does({ type: 'edits', parts: [edit('h1', 'One', 'Ana')], moves: [] })
  ben.does({ type: 'edits', parts: [edit('h2', 'Two', 'Ben')], moves: [] })
  await met(server, ana.draft, ben.draft)
  await soon(80)
  const both = DECK.replace('One', 'Ana').replace('Two', 'Ben')
  for (const { draft, page, state } of [ana, ben]) {
    expect(draft.text).toBe(both)
    expect(page().made).toBe(both)
    expect(state.loads.length).toBeLessThanOrEqual(3)
  }
  // And from there, by the places of the new source.
  ana.does({ type: 'edits', parts: [{ at: both.indexOf('<h2'), tag: 'h2', text: { from: 'Ben', to: 'Both' } }], moves: [] })
  await met(server, ana.draft, ben.draft)
  expect(server.versions.at(-1)).toBe(both.replace('Ben', 'Both'))
})

it('does not take what a page says by itself of a deck', async () => {
  const server = new Server([DECK])
  const { draft, editor, state, does } = await person(server, ListedCanvas)
  state.acted = false
  does({ type: 'edits', parts: [edit('h1', 'One', 'Spam')], moves: [] })
  await met(server, draft)
  expect([draft.text, server.versions.length, !!editor.note]).toEqual([DECK, 1, true])
})

it('keeps a change made before anybody listened, while others typed since that version', async () => {
  const server = new Server([PAGE])
  const other = await server.edit({ flush: 1 })
  other.doc.getText('source').insert(PAGE.indexOf('Words'), 'More ')
  await soon()
  const at = PAGE.indexOf('<h1')
  const one = await person(server, LiveCanvas, { ...nothing, parts: [{ at, tag: 'h1', text: { from: 'Title', to: 'Hello' } }] })
  expect(one.draft.text).toBe(PAGE.replace('Title', 'Hello').replace('Words', 'More Words'))
  expect(one.state.loads).toEqual([])
})

it('says so when a change was made on a canvas that nobody knows', async () => {
  const server = new Server([PAGE])
  const one = await person(server, LiveCanvas)
  const strange = new Page(PAGE, 'f'.repeat(64))
  await one.editor.shows(strange, () => ({ ...nothing, tweaks: { '--gap': '32px' } }))
  await soon()
  expect(one.state.loads).toEqual([undefined])
  expect(one.editor.note).toMatch(/Make that change again/)
})
