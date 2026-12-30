import { createHash } from 'node:crypto'
import { canvasIn, isMarked, startTags } from '../../src/renderer/src/features/library/edit/markup'

// A small design canvas and a small deck, for the pages that have boards or slides. They say to the window around them
// what the pages host's own canvas says, and do what it does with a part: drag it, or press twice and type.

const SKIN = `<style>
  body { margin: 0; background: #ecedf0; font: 15px/1.4 system-ui; color: #16181d; overflow: hidden }
  #bar { position: fixed; right: 12px; top: 12px; z-index: 9; display: flex; gap: 8px; align-items: center; padding: 6px 10px; border-radius: 10px; background: #fff; box-shadow: 0 1px 4px #0003; font-size: 12px }
  #bar button { font: inherit; border: 0; background: #eef0f3; border-radius: 6px; padding: 4px 8px }
  [contenteditable] { outline: 2px solid #0a66ff; outline-offset: 2px }
</style>`

/** Runs in the frame. Both kinds: the parts, and what is said of their changes. */
const PARTS = `
  const say = (m) => parent.postMessage({ nexusDesign: 1, ...m }, '*'), at = (e) => +e.dataset.nxAt
  const place = new URLSearchParams(location.hash.slice(1)), edits = new Map(), values = {}, moves = [], set = {}
  let live = false, seq = 0, dirty = new Set()
  const shape = (e) => ({ translate: e.style.translate, width: e.style.width, height: e.style.height })
  const all = () => say({ type: 'edits', edits: [...moves, ...edits.values()] })
  const changed = (e, from) => {
    const old = edits.get(at(e)) || { at: at(e), tag: e.localName }
    if (from !== undefined) old.text = { from: old.text ? old.text.from : from, to: e.textContent }; else old.style = shape(e)
    edits.set(at(e), old)
    if (live) { dirty.add(at(e)); say({ type: 'change', seq: ++seq, parts: [{ at: at(e), tag: e.localName, ...(from !== undefined ? { text: e.textContent } : { shape: shape(e) }) }], tweaks: {} }) }
    all()
  }
  const part = (e) => e.target.closest('[data-nx-at]:not([data-artboard],[data-slide])')
  addEventListener('dblclick', (e) => {
    const p = part(e); if (!p || p.childElementCount) return
    const from = p.textContent; p.contentEditable = 'plaintext-only'; p.focus(); getSelection().selectAllChildren(p)
    const typed = () => live && (seq++, say({ type: 'change', seq, parts: [{ at: at(p), tag: p.localName, text: p.textContent }], tweaks: {} }))
    p.oninput = typed
    p.onblur = () => { p.oninput = p.onblur = null; p.removeAttribute('contenteditable'); if (p.textContent !== from) changed(p, from) }
    p.onkeydown = (k) => { k.stopPropagation(); if (k.key === 'Enter' || k.key === 'Escape') { k.preventDefault(); p.blur() } }
  })
  addEventListener('pointerdown', (e) => {
    const p = part(e); if (!p || p.isContentEditable) return
    const [x, y] = [e.clientX, e.clientY], [a = 0, b = 0] = p.style.translate.split(' ').map(parseFloat).map((n) => n || 0); let moved = false
    const move = (n) => { if (!moved && Math.hypot(n.clientX - x, n.clientY - y) < 3) return; moved = true; p.style.translate = (a + n.clientX - x) + 'px ' + (b + n.clientY - y) + 'px' }
    addEventListener('pointermove', move)
    addEventListener('pointerup', () => { removeEventListener('pointermove', move); if (moved) changed(p) }, { once: true })
  })
  addEventListener('message', ({ data }) => {
    if (data.type === 'live') live = data.on
    if (data.type !== 'patch') return
    for (const { at: n, text, shape } of data.parts) {
      const p = document.querySelector('[data-nx-at="' + n + '"]'); if (!p) continue
      if (data.ack < seq && dirty.has(n)) continue
      if (text !== undefined && !p.isContentEditable) p.textContent = text
      if (shape) Object.assign(p.style, shape)
    }
    if (data.ack >= seq) dirty.clear()
    // A setting that the person changed since then stays theirs.
    for (const [name, value] of Object.entries(data.tweaks)) { if (set[name] > data.ack) continue; document.documentElement.style.setProperty(name, value); const c = document.querySelector('[name="' + name + '"]'); if (c) c.value = parseFloat(value) }
  })
  addEventListener('keydown', (e) => e.key === 'Escape' && say({ type: 'escape' }))`

const DESIGN = `
  const world = document.querySelector('main'), [vx, vy, vz] = (place.get('nx-view') || '40,70,1').split(',').map(Number)
  const view = { x: vx, y: vy }, draw = () => { world.style.transform = 'translate(' + view.x + 'px,' + view.y + 'px)'; say({ type: 'view', hash: 'nx-view=' + view.x + ',' + view.y + ',' + vz }) }
  addEventListener('wheel', (e) => { view.x -= e.deltaX; view.y -= e.deltaY; draw() })
  const gap = document.querySelector('[name="--gap"]')
  gap.value = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--gap'))
  gap.oninput = () => { values['--gap'] = gap.value + 'px'; document.documentElement.style.setProperty('--gap', values['--gap']); if (live) say({ type: 'change', seq: (set['--gap'] = ++seq), parts: [], tweaks: { '--gap': values['--gap'] } }); say({ type: 'tweaks', values }) }
  say({ type: 'ready', artboards: [...document.querySelectorAll('[data-artboard]')].map((b) => b.dataset.artboard), source: SOURCE }); draw()`

const DECK = `
  let slides = [...document.querySelectorAll('[data-slide]')], now = Math.max(0, (+place.get('nx-slide') || 1) - 1)
  if (place.has('nx-bare')) document.body.dataset.bare = ''
  const show = () => { slides.forEach((s, i) => (s.hidden = i !== now)); document.querySelector('#n').textContent = now + 1 + ' / ' + slides.length }
  const go = (n) => { now = Math.max(0, Math.min(slides.length - 1, n)); show(); say({ type: 'view', hash: 'nx-slide=' + (now + 1) }) }
  const ready = () => say({ type: 'ready', slides: slides.map((s) => s.dataset.slide), notes: slides.map((s) => s.querySelector('[data-notes]')?.textContent || '') })
  document.querySelector('#present').onclick = () => say({ type: 'present' })
  document.querySelector('#presenter').onclick = () => say({ type: 'presenter' })
  document.querySelector('#later').onclick = () => {
    if (now > slides.length - 2) return
    const [one, next] = [slides[now], slides[now + 1]], before = slides[now + 2]
    next.after(one); slides = [...document.querySelectorAll('[data-slide]')]
    moves.push({ kind: 'moveSlide', at: at(one), before: before ? at(before) : null }); all(); ready(); go(now + 1)
  }
  addEventListener('keydown', (e) => { if (e.key === 'ArrowRight') go(now + 1); if (e.key === 'ArrowLeft') go(now - 1) })
  addEventListener('hashchange', () => { now = +new URLSearchParams(location.hash.slice(1)).get('nx-slide') - 1; show() })
  addEventListener('message', ({ data }) => data.type === 'goto' && go(data.index))
  show(); ready(); if (!place.has('nx-bare')) go(now)`

/** Each part gets its place in the source. */
function marked(source: string) {
  let [out, last] = ['', 0]
  for (const { at, name } of startTags(source).filter(isMarked)) {
    const to = at + 1 + name.length
    out += `${source.slice(last, to)} data-nx-at="${at}"`
    last = to
  }
  return out + source.slice(last)
}
/** What is in the frame of a page with boards or slides. Undefined: it has none. */
export function canvasOf(source: string): string | undefined {
  const kind = canvasIn(source)
  if (!kind) return undefined
  const sha = createHash('sha256').update(source).digest('hex')
  const bar = kind === 'design' ? '<label>Gap <input type="range" name="--gap" min="8" max="64"></label>' : '<span id="n"></span><button id="later">Move later</button><button id="presenter">Presenter view</button><button id="present">Present</button>'
  return `${SKIN}<main>${marked(source)}</main><div id="bar">${bar}</div><script>{const SOURCE=${JSON.stringify(sha)};${PARTS};${kind === 'design' ? DESIGN : DECK}}</script>`
}

export const DESIGN_SOURCE = `<style>
  :root {
    --gap: 24px; /* @tweak range 8 64 4 "Gap" */
  }
  main { display: flex; gap: 32px; width: max-content }
  section { box-sizing: border-box; width: 280px; height: 440px; padding: 28px; border-radius: 16px; background: #fff; display: flex; flex-direction: column; gap: var(--gap) }
  h1 { font-size: 24px; line-height: 1.2; margin: 0 }
  p { margin: 0; color: #5a6070 }
  b { padding: 12px; border-radius: 8px; background: #16181d; color: #fff; text-align: center; font-weight: 500 }
</style>
<section data-artboard="Welcome" data-id="W1">
  <h1>Welcome to Acme</h1>
  <p>Bring your team in three steps.</p>
  <b>Start</b>
</section>
<section data-artboard="Invite" data-id="W2">
  <h1>Who works with you?</h1>
  <p>They get a link by email.</p>
  <b>Send the links</b>
</section>
`
const slide = (name: string, notes: string, title: string, words: string) => `<section data-slide="${name}">
  <h1>${title}</h1>
  <p>${words}</p>${notes && `\n  <aside data-notes>${notes}</aside>`}
</section>
`
export const DECK_SOURCE = `<style>
  [data-slide] { box-sizing: border-box; width: 100vw; height: 100vh; padding: 9vw; background: #16213a; color: #fff }
  [data-slide] h1 { font-size: 6vw; line-height: 1.1; margin: 0 0 2vw }
  [data-slide] p { font-size: 2.6vw; margin: 0; color: #c4cee2 }
  [data-notes], [data-bare] #bar { display: none }
</style>
${slide('Start', 'Say hello, and who is in the room.', 'Where we are', 'The first quarter, in three slides.')}${slide('Growth', 'Name the two teams that joined in March. Then stop for questions.', 'Forty teams', 'Twelve more than in December.')}${slide('Next', '', 'What comes next', 'The phone, and prices for large teams.')}`
