import type { FilmComposition, FilmSource } from '../../shared/contract/film'
import type { FilmPicked, FromFilm } from '../../shared/film/messages'
import { keys } from './protocol'

type Mode = 'element' | 'area' | null
interface Picture {
  revision: string
  frame: number
  composition: FilmComposition
  stage: HTMLElement
  sources: FilmSource[]
}

export function bounds(view: { width: number; height: number }, film: { width: number; height: number }) {
  const scale = Math.min(view.width / film.width, view.height / film.height)
  const width = film.width * scale
  const height = film.height * scale
  return { x: (view.width - width) / 2, y: (view.height - height) / 2, width, height }
}

type Box = FilmPicked['area']
export function area(box: Box, image: Box) {
  const x = Math.max(box.x, image.x)
  const y = Math.max(box.y, image.y)
  const width = Math.min(box.x + box.width, image.x + image.width) - x
  const height = Math.min(box.y + box.height, image.y + image.height) - y
  if (width <= 0 || height <= 0) return null
  return { x: (x - image.x) / image.width, y: (y - image.y) / image.height, width: width / image.width, height: height / image.height }
}

function selector(node: Element, stage: Element) {
  const path = []
  for (let at: Element | null = node; at && at !== stage && at.parentElement; at = at.parentElement) {
    const index = Array.prototype.indexOf.call(at.parentElement.children, at) + 1
    path.unshift(at.localName + ':nth-child(' + index + ')')
  }
  return path.join(' > ').slice(-1000)
}

export function pointing(picture: () => Picture | undefined, send: (message: FromFilm) => void, signal: AbortSignal) {
  const host = document.createElement('div')
  const box = document.createElement('div')
  const shadow = host.attachShadow({ mode: 'closed' })
  shadow.append(box)
  document.body.append(host)
  host.style.cssText = 'position:fixed;inset:0;z-index:2147483647;cursor:crosshair;display:none'
  box.style.cssText = 'position:absolute;outline:2px solid Highlight;pointer-events:none;display:none'
  let mode: Mode = null
  let target: Element | null = null
  let start: PointerEvent | undefined
  let picked: FilmPicked | undefined
  function set(value: Mode) {
    mode = value
    host.style.display = mode ? 'block' : 'none'
    start = picked = undefined
    target = null
    box.style.display = 'none'
  }
  function mark(rect?: Box) {
    const current = picture()
    picked = undefined
    box.style.display = 'none'
    if (!current || !rect) return
    const { composition, stage, revision, frame, sources } = current
    const image = bounds({ width: innerWidth, height: innerHeight }, composition)
    const crop = area(rect, image)
    if (!crop) return
    const source = target?.closest('[data-film-source]')?.getAttribute('data-film-source')
    const element = target && { text: (target.textContent ?? '').trim().slice(0, 500), selector: selector(target, stage), source: source ? sources[Number(source)] ?? null : null }
    picked = { revision, frame, area: crop, element }
    Object.assign(box.style, { display: 'block', left: image.x + crop.x * image.width + 'px', top: image.y + crop.y * image.height + 'px',
      width: crop.width * image.width + 'px', height: crop.height * image.height + 'px' })
  }
  function move(event: PointerEvent) {
    const { clientX: x, clientY: y } = event
    if (mode === 'element') {
      const current = picture()
      target = document.elementsFromPoint(x, y).find((item) => item !== current?.stage && current?.stage.contains(item)) ?? null
      mark(target?.getBoundingClientRect())
    } else if (start) {
      mark({ x: Math.min(x, start.clientX), y: Math.min(y, start.clientY), width: Math.abs(x - start.clientX), height: Math.abs(y - start.clientY) })
    }
  }
  host.onpointermove = move
  host.onpointerdown = (event) => {
    start = event
    host.setPointerCapture(event.pointerId)
    move(event)
  }
  host.onpointerup = (event) => {
    if (!start) return
    move(event)
    start = undefined
    if (picked) send({ kind: 'picked', ...picked })
  }
  host.onpointercancel = () => set(mode)
  window.addEventListener('keydown', (event) => {
    if (event.target instanceof Element && event.target.closest('input,textarea,select,[contenteditable]')) return
    const key = keys(event, !!mode)
    if (!key) return
    event.preventDefault()
    event.stopPropagation()
    if (key === 'Escape') {
      set(null)
      send({ kind: 'left' })
    } else if (key === 'ArrowUp') {
      if (target?.parentElement && target.parentElement !== picture()?.stage) {
        target = target.parentElement
        mark(target.getBoundingClientRect())
        if (picked) send({ kind: 'picked', ...picked })
      }
    } else send({ kind: 'key', key })
  }, { capture: true, signal })
  signal.addEventListener('abort', () => host.remove())
  return set
}
