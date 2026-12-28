// Runs inside an open doc or site, once the person asks to comment on a part of it (src/main/pointing.ts). It frames
// the part under the pointer, and says which one was pressed. A board and a deck have a Comment tool of their own.
//
// It gives the page nothing: it speaks by `postMessage` as the page itself can, and the app takes only places from it
// (features/library/spots.ts). While it is on, the page gets no presses.
/* global window, document, scrollX, scrollY */
;(() => {
  if (window.__nexusPointing || window.parent === window) return
  const root = document.querySelector('main.page-doc') ?? document.body
  if (!root || document.querySelector('[data-artboard],[data-slide],[data-board]')) return
  window.__nexusPointing = true
  const CONTROL = 'a,button,input,select,textarea,summary,label,[role=button],[role=link],[role=tab],[role=checkbox],[role=menuitem]'
  let on = false
  let pins = []
  let active = null
  let down

  const layer = document.createElement('div')
  layer.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483646'
  // Closed: the page's own styles do not reach it.
  const inside = layer.attachShadow({ mode: 'closed' })
  const box = document.createElement('div')
  box.style.cssText = 'position:fixed;display:none;box-sizing:border-box;border-radius:4px;border:1.5px solid #2f6feb;background:rgba(47,111,235,.1)'
  inside.append(box)
  document.documentElement.append(layer)

  const say = (message) => window.parent.postMessage({ nexusDesign: 1, ...message }, '*')
  const short = (text, most) => {
    const plain = (text ?? '').replace(/\s+/g, ' ').trim()
    return plain.length > most ? `${plain.slice(0, most - 1).trimEnd()}…` : plain
  }
  const partAt = (x, y) => {
    const found = document.elementFromPoint(x, y)
    return found && root.contains(found) ? (found.closest(CONTROL) ?? found) : null
  }
  /** What the person sees there: `Button "Start"`. */
  const nameOf = (part) => {
    const tag = part.localName
    const kind = part.getAttribute('role') === 'button' || tag === 'button' || tag === 'summary' ? 'Button' : tag === 'a' ? 'Link' : /^(input|select|textarea)$/.test(tag) ? 'Field' : tag === 'img' || tag === 'svg' || tag === 'canvas' ? 'Picture' : /^h[1-6]$/.test(tag) ? 'Heading' : /^(td|th)$/.test(tag) ? 'Cell' : 'Part'
    const words = short(part.getAttribute('aria-label') || part.alt || part.innerText || part.placeholder, 60)
    return words ? `${kind} “${words}”` : kind
  }
  /** Where it is under the page: `2.0.5`. */
  const pathOf = (part) => {
    const steps = []
    for (let node = part; node && node !== root; node = node.parentElement) steps.unshift([...(node.parentElement?.children ?? [])].indexOf(node))
    return steps.length && steps.length <= 64 ? steps.join('.') : undefined
  }
  const partOf = (path) => path?.split('.').reduce((node, step) => node?.children[step] ?? null, root)

  const place = () => {
    for (const old of inside.querySelectorAll('button')) old.remove()
    for (const pin of pins) {
      if (!on && pin.id !== active) continue
      const at = partOf(pin.path)?.getBoundingClientRect()
      const x = at && pin.px !== undefined ? at.left + pin.px * at.width : pin.x - scrollX
      const y = at && pin.py !== undefined ? at.top + pin.py * at.height : pin.y - scrollY
      const mark = document.createElement('button')
      mark.textContent = String(pin.n)
      mark.style.cssText = `position:fixed;left:${Math.round(x)}px;top:${Math.round(y)}px;transform:translate(-50%,-50%);width:22px;height:22px;padding:0;border-radius:11px;border:2px solid #fff;box-shadow:0 1px 4px rgba(0,0,0,.3);font:600 11px system-ui,sans-serif;color:#fff;background:${pin.id === active ? '#2f6feb' : '#333'};pointer-events:auto;cursor:pointer`
      mark.onclick = (event) => {
        event.stopPropagation()
        say({ type: 'pin-open', id: pin.id })
      }
      inside.append(mark)
    }
  }
  const frame = (part) => {
    box.style.display = part ? 'block' : 'none'
    if (!part) return
    const at = part.getBoundingClientRect()
    Object.assign(box.style, { left: `${at.left - 3}px`, top: `${at.top - 3}px`, width: `${at.width + 6}px`, height: `${at.height + 6}px` })
  }
  const ours = (event) => event.composedPath().includes(layer)
  const swallow = (event) => {
    if (!on || ours(event)) return
    event.preventDefault()
    event.stopImmediatePropagation()
  }
  for (const name of ['click', 'dblclick', 'auxclick', 'submit', 'contextmenu', 'mousedown', 'mouseup', 'touchstart']) window.addEventListener(name, name === 'mousedown' ? (event) => on && !ours(event) && event.stopImmediatePropagation() : swallow, { capture: true, passive: false })
  window.addEventListener('pointermove', (event) => on && !event.buttons && frame(ours(event) ? null : partAt(event.clientX, event.clientY)), true)
  window.addEventListener('pointerdown', (event) => {
    if (!on || ours(event)) return
    event.stopImmediatePropagation()
    down = [event.clientX, event.clientY]
  }, true)
  window.addEventListener('pointerup', (event) => {
    if (!on || !down || ours(event)) return
    event.stopImmediatePropagation()
    const [x, y] = [event.clientX, event.clientY]
    const dragged = Math.abs(x - down[0]) + Math.abs(y - down[1]) > 3
    down = undefined
    // A drag marks a passage, which the page says by itself.
    const part = !dragged && partAt(x, y)
    if (!part) return
    const at = part.getBoundingClientRect()
    const path = pathOf(part)
    const within = (value) => Math.min(1, Math.max(0, value))
    say({
      type: 'pin',
      pin: {
        board: 'page',
        x: Math.max(0, Math.round(x + scrollX)),
        y: Math.max(0, Math.round(y + scrollY)),
        tag: part.localName,
        layer: nameOf(part),
        ...(path && { path }),
        ...(at.width > 0 && at.height > 0 && { px: within((x - at.left) / at.width), py: within((y - at.top) / at.height) }),
      },
    })
  }, true)
  window.addEventListener('keydown', (event) => on && event.key === 'Escape' && (event.stopImmediatePropagation(), say({ type: 'escape' })), true)
  window.addEventListener('scroll', () => (frame(null), place()), true)
  window.addEventListener('resize', place)
  window.addEventListener('message', ({ source, data }) => {
    if (source !== window.parent || data?.nexusDesign !== 1) return
    if (data.type === 'point') {
      on = data.on === true
      document.documentElement.style.cursor = on ? 'crosshair' : ''
      if (!on) frame(null)
    } else if (data.type === 'pins') {
      pins = data.pins.filter(({ board }) => board === 'page')
      active = data.active
    } else if (data.type === 'focus') partOf(pins.find(({ id }) => id === data.id)?.path)?.scrollIntoView({ block: 'center' })
    else return
    place()
  })
})()
