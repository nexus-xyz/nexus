import type { Input } from './protocol'

export const HELD_INPUTS = 64
export const HOLD_MS = 2_000

export function capture(event: KeyboardEvent | WheelEvent | PointerEvent, left = 0, top = 0): Input {
  const { ctrlKey, shiftKey, altKey, metaKey } = event
  return {
    type: event.type as Input['type'], ctrlKey, shiftKey, altKey, metaKey,
    clientX: 'clientX' in event ? event.clientX - left : 0, clientY: 'clientY' in event ? event.clientY - top : 0,
    button: 'button' in event ? event.button : 0, buttons: 'buttons' in event ? event.buttons : 0,
    pointerId: 'pointerId' in event ? event.pointerId : 0,
    deltaX: 'deltaX' in event ? event.deltaX : 0, deltaY: 'deltaY' in event ? event.deltaY : 0,
    deltaMode: 'deltaMode' in event ? event.deltaMode : 0,
    key: 'key' in event ? event.key : '', code: 'code' in event ? event.code : '',
  }
}

export class Held {
  private queue: { at: number; event: Input }[] = []
  add(event: Input) {
    const at = Date.now()
    while (this.queue.length && this.queue[0]!.at + HOLD_MS < at) this.queue.shift()
    const last = this.queue.at(-1)
    if (last && last.at + HOLD_MS >= at && event.type === 'wheel' && last.event.type === 'wheel' &&
      event.deltaMode === last.event.deltaMode && event.ctrlKey === last.event.ctrlKey && event.shiftKey === last.event.shiftKey &&
      event.altKey === last.event.altKey && event.metaKey === last.event.metaKey) {
      last.event.deltaX += event.deltaX
      last.event.deltaY += event.deltaY
    } else if (last && event.type === 'pointermove' && last.event.type === 'pointermove' && event.pointerId === last.event.pointerId) {
      last.event = event
    } else if (this.queue.length < HELD_INPUTS) this.queue.push({ at, event })
  }
  drain() {
    return this.queue.splice(0).filter(({ at }) => at + HOLD_MS >= Date.now()).map(({ event }) => event)
  }
}

/** A replayed pointerdown cannot start Chromium's own text drag. Continue it with the same caret endpoints. */
function startSelection(target: Element, input: Input) {
  if (!target.closest('.textLayer') || input.button !== 0) return
  const first = document.caretPositionFromPoint(input.clientX, input.clientY)
  if (!first) return
  const drag = new AbortController()
  const options = { signal: drag.signal, capture: true }
  window.addEventListener('pointermove', event => {
    if (event.pointerId !== input.pointerId) return
    if (!event.buttons) return drag.abort()
    const to = document.caretPositionFromPoint(event.clientX, event.clientY)
    if (to) document.getSelection()?.setBaseAndExtent(first.offsetNode, first.offset, to.offsetNode, to.offset)
  }, options)
  for (const name of ['pointerup', 'pointercancel', 'blur']) window.addEventListener(name, () => drag.abort(), options)
}

export function replay(pages: HTMLElement, events: Input[]) {
  let pressed: Element | undefined
  for (const input of events) {
    const init = { ...input, bubbles: true, cancelable: true }
    const target = document.elementFromPoint(input.clientX, input.clientY) ?? pages
    if (input.type === 'keydown') {
      if (!pages.dispatchEvent(new KeyboardEvent('keydown', init))) continue
      const keys: Record<string, number> = { PageUp: -pages.clientHeight, PageDown: pages.clientHeight, ArrowUp: -40, ArrowDown: 40, ' ': pages.clientHeight * (input.shiftKey ? -1 : 1), Home: -pages.scrollHeight, End: pages.scrollHeight }
      pages.scrollBy(input.key === 'ArrowLeft' ? -40 : input.key === 'ArrowRight' ? 40 : 0, keys[input.key] ?? 0)
    } else if (input.type === 'wheel') {
      if (!target.dispatchEvent(new WheelEvent('wheel', init))) continue
      const factor = input.deltaMode === 1 ? 16 : input.deltaMode === 2 ? pages.clientHeight : 1
      pages.scrollBy(input.deltaX * factor, input.deltaY * factor)
    } else {
      const allowed = target.dispatchEvent(new PointerEvent(input.type, init))
      if (input.type === 'pointerdown') {
        pressed = target
        if (allowed) startSelection(target, input)
        if (allowed && target instanceof HTMLElement) target.closest<HTMLElement>('button,input,textarea,[tabindex]')?.focus({ preventScroll: true })
      }
      if (input.type === 'pointerup' || input.type === 'pointercancel') {
        if (input.type === 'pointerup' && input.button === 0 && pressed === target && !document.getSelection()?.toString()) {
          target.dispatchEvent(new MouseEvent('click', init))
        }
        pressed = undefined
      }
    }
  }
  if (pressed) {
    const target = pressed
    // A real release after a replayed press has no matching native click.
    window.addEventListener('pointerup', event => {
      if (event.button === 0 && event.target === target && !document.getSelection()?.toString()) {
        target.dispatchEvent(new MouseEvent('click', { ...capture(event), bubbles: true, cancelable: true }))
      }
    }, { once: true })
  }
}
