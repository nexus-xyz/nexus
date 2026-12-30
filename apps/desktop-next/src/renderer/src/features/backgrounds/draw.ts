import type { Say } from './art.worker'
import type { Art } from './choice'
import { gridOf, MEADOW_PARTS } from './fields'

export interface Drawing {
  move(on: boolean): void
  colour(on: boolean): void
  stop(): void
}

/** Of the room and not of the canvas: that one fades from colour to colour, and would answer with the old one. */
const inkOf = (room: Element) => (getComputedStyle(room).color.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number)

/** Lays a canvas of dots in `room`, which `worker` draws, and keeps it to the room's size and the theme's ink. `start` goes to
 *  the worker with its first words. `seen`: its first picture is there. */
export function dots(
  room: HTMLElement,
  worker: Worker,
  gridOf: (width: number, height: number, density: number) => { cell: number; dot: number; cols: number; rows: number },
  start: object,
  seen?: () => void,
  /** What the worker is told of the theme's colours, at the start and each time they change. */
  inks: () => object = () => ({ ink: inkOf(room) }),
) {
  const canvas = document.createElement('canvas')
  // There with its first picture.
  canvas.className = 'turn-pose absolute top-0 left-0 max-w-none opacity-0'
  canvas.style.imageRendering = 'pixelated'
  room.append(canvas)
  const say = (words: object, move: Transferable[] = []) => worker.postMessage(words, move)

  let was = ''
  const fit = () => {
    const density = devicePixelRatio
    const [width, height] = [Math.round(room.clientWidth * density), Math.round(room.clientHeight * density)]
    const now = `${width} ${height} ${density}`
    if (!width || !height || now === was) return
    was = now
    const { cell, dot, cols, rows } = gridOf(width, height, density)
    const side = cell / density
    canvas.style.width = `${cols * side}px`
    canvas.style.height = `${rows * side}px`
    // The canvas has a pixel for each cell. The gaps between the dots are cut out of it here.
    const cut = `black ${dot / density}px, transparent 0`
    canvas.style.maskImage = `linear-gradient(90deg, ${cut}), linear-gradient(${cut})`
    canvas.style.maskSize = `${side}px ${side}px`
    canvas.style.maskComposite = 'intersect'
    return { width, height, density }
  }
  const first = fit() ?? { width: 1, height: 1, density: 1 }
  const offscreen = canvas.transferControlToOffscreen()
  say({ kind: 'start', canvas: offscreen, ...first, ...inks(), ...start }, [offscreen])
  worker.addEventListener('message', ({ data }) => {
    if (data !== 'drawn') return
    canvas.classList.remove('opacity-0')
    seen?.()
  })

  // A window that is dragged wider asks once it rests.
  let later: ReturnType<typeof setTimeout>
  const sizes = new ResizeObserver(() => {
    clearTimeout(later)
    later = setTimeout(() => {
      const size = fit()
      if (size) say({ kind: 'size', ...size })
    }, 120)
  })
  sizes.observe(room)
  const tint = () => {
    say({ kind: 'ink', ...inks() })
    // Once more when the page has the new colours for certain: ink of the old theme cannot be seen on the new one.
    requestAnimationFrame(() => say({ kind: 'ink', ...inks() }))
  }
  const dark = matchMedia('(prefers-color-scheme: dark)')
  dark.addEventListener('change', tint)
  const pinned = new MutationObserver(tint)
  pinned.observe(document.documentElement, { attributeFilter: ['data-theme'] })

  return {
    say,
    tint,
    stop() {
      clearTimeout(later)
      sizes.disconnect()
      pinned.disconnect()
      dark.removeEventListener('change', tint)
      worker.terminate()
      // It fades out over the one that takes its place.
      canvas.classList.add('opacity-0')
      setTimeout(() => canvas.remove(), 1_000)
    },
  }
}

/** Coloured Meadow's tokens (tokens.css), whole here so that Tailwind keeps them. */
const MEADOW: Record<(typeof MEADOW_PARTS)[number], string> = { sky: '--color-meadow-sky', cloud: '--color-meadow-cloud', hills: '--color-meadow-hills', grass: '--color-meadow-grass' }

/** A token's colour in `room`'s theme: `light-dark()` is worked out only on a property that uses it. */
function colourOf(room: Element, token: string) {
  const probe = document.createElement('i')
  probe.style.color = `var(${token})`
  room.append(probe)
  const rgb = inkOf(probe)
  probe.remove()
  return rgb
}

/** Puts `art` in `room`, coloured if it has colours and `coloured` says so. */
export function draw(room: HTMLElement, art: Art, moving: boolean, coloured: boolean, seen?: () => void): Drawing {
  const worker = new Worker(new URL('./art.worker.ts', import.meta.url), { type: 'module' })
  let colour = coloured
  const inks = () => ({ ink: inkOf(room), colours: colour && art === 'meadow' ? MEADOW_PARTS.map((part) => colourOf(room, MEADOW[part])) : undefined })
  const { say, stop, tint } = dots(room, worker, gridOf, { art, moving }, seen, inks)
  return {
    move: (on) => say({ kind: 'moving', moving: on } satisfies Say),
    colour(on) {
      colour = on
      tint()
    },
    stop,
  }
}
