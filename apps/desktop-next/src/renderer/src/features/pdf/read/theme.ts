// Pages on white, sepia or dark paper (nexus #2546, #2913). Each colour's lightness goes from the theme's paper to its
// ink in OKLab. On dark paper, text and greys turn over, but a colour keeps its own lightness, gently lifted: a pale
// cyan stays pale, and a figure is no photo negative.

export type PageTheme = 'light' | 'sepia' | 'dark'
type Rgb = readonly [number, number, number]

export const PAPER: Record<PageTheme, number> = { light: 0xffffff, sepia: 0xf4ecd8, dark: 0x1c1c1e }
export const INK: Record<PageTheme, number> = { light: 0x000000, sepia: 0x3b2f23, dark: 0xd6d6d8 }

export const rgbOf = (hex: number): Rgb => [((hex >> 16) & 255) / 255, ((hex >> 8) & 255) / 255, (hex & 255) / 255]
const linear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
const gamma = (c: number) => (c <= 0.0031308 ? c * 12.92 : 1.055 * Math.max(c, 0) ** (1 / 2.4) - 0.055)
const clamp = (value: number) => Math.min(Math.max(value, 0), 1)

export function oklab(rgb: Rgb): Rgb {
  const [r, g, b] = rgb.map(linear) as unknown as Rgb
  const l = Math.cbrt(0.41222146 * r + 0.53633255 * g + 0.051445995 * b)
  const m = Math.cbrt(0.2119035 * r + 0.6806995 * g + 0.10739696 * b)
  const s = Math.cbrt(0.08830246 * r + 0.28171885 * g + 0.6299787 * b)
  return [0.21045426 * l + 0.7936178 * m - 0.004072047 * s, 1.9779985 * l - 2.4285922 * m + 0.4505937 * s, 0.025904037 * l + 0.78277177 * m - 0.80867577 * s]
}
function fromOklab([l, a, b]: Rgb): Rgb {
  const x = (l + 0.39633778 * a + 0.21580376 * b) ** 3
  const y = (l - 0.105561346 * a - 0.06385417 * b) ** 3
  const z = (l - 0.08948418 * a - 1.2914855 * b) ** 3
  return [4.0767417 * x - 3.3077116 * y + 0.23096994 * z, -1.268438 * x + 2.6097574 * y - 0.34131938 * z, -0.0041960863 * x - 0.7034186 * y + 1.7076147 * z].map(gamma) as unknown as Rgb
}

export const contrast = (a: Rgb, b: Rgb) => {
  const light = (rgb: Rgb) => 0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2]) + 0.05
  const [x, y] = [light(a), light(b)]
  return Math.max(x, y) / Math.min(x, y)
}

/** From grey to a colour of its own, in OKLab's chroma. In between the two ways blend, so soft edges do not step. */
export const COLOUR_FROM = 0.012
export const COLOUR_FULL = 0.045
/** On dark paper the soft edge of a letter is as strong as if it were drawn light on dark: small print is not dim. */
export const INK_CURVE = 0.7
export const LIFT_FLOOR = 0.35
export const LIFT_RANGE = 0.5

/** `rgb`, each 0 to 1, on the theme's paper. */
export function themed(theme: PageTheme, rgb: Rgb): Rgb {
  if (theme === 'light') return rgb
  const [l, a, b] = oklab(rgb)
  const [paper, ink] = [oklab(rgbOf(PAPER[theme])), oklab(rgbOf(INK[theme]))]
  const inked = theme === 'dark' ? clamp(1 - l) ** INK_CURVE : clamp(1 - l)
  const chroma = theme === 'dark' ? 0.85 : 1
  const out = [0, 1, 2].map((n) => paper[n]! + (ink[n]! - paper[n]!) * inked) as [number, number, number]
  out[1] += a * chroma
  out[2] += b * chroma
  if (theme === 'dark') {
    const t = clamp((Math.hypot(a, b) - COLOUR_FROM) / (COLOUR_FULL - COLOUR_FROM))
    const weight = t * t * (3 - 2 * t)
    out[0] += (LIFT_FLOOR + LIFT_RANGE * clamp(l) - out[0]) * weight
    out[1] += (a * chroma - out[1]) * weight
    out[2] += (b * chroma - out[2]) * weight
  }
  return fromOklab(out).map(clamp) as unknown as Rgb
}

// A coloured stroke has already been blended with white at its edge. Look for paper and
// a stronger sample of the same ink next to it. A flat pale fill has no such neighbour.
export const EDGE_TOLERANCE = 3
const darkPaper = rgbOf(PAPER.dark).map((v) => v * 255)
const depth = (data: Uint8ClampedArray, at: number) => 255 - Math.min(data[at]!, data[at + 1]!, data[at + 2]!)

/** `rgba`, eight bits a channel, on the theme's paper. The slow way: 64 levels a channel, and greys as they are. */
export function recolour(theme: PageTheme, rgba: Uint8ClampedArray, width = rgba.length / 4): void {
  const known = new Map<number, Rgb>()
  const stride = width * 4
  // Keep the source row and the row above it, not a second copy of the whole page.
  let above = new Uint8ClampedArray(theme === 'dark' ? stride : 0)
  let row = new Uint8ClampedArray(above.length)
  for (let at = 0; at < rgba.length; at += 4) {
    const x = at % stride
    if (!x && theme === 'dark') {
      const spare = above
      above = row
      row = spare
      row.set(rgba.subarray(at, at + stride))
    }
    let [r, g, b] = [rgba[at]!, rgba[at + 1]!, rgba[at + 2]!]
    let coverage = 1
    if (theme === 'dark' && (r !== g || g !== b)) {
      const here = depth(row, x)
      const left = x ? depth(row, x - 4) : here
      const right = x + 4 < stride ? depth(row, x + 4) : here
      const up = at >= stride ? depth(above, x) : here
      const down = at + stride < rgba.length ? depth(rgba, at + stride) : here
      const ink = Math.max(left, right, up, down)
      if (Math.min(left, right, up, down) === 0 && ink > here) {
        const source = ink === left || ink === right ? row : ink === up ? above : rgba
        const i = ink === left ? x - 4 : ink === right ? x + 4 : ink === up ? x : at + stride
        const ratio = here / ink
        const matches = (value: number, channel: number) => Math.abs(255 - value - ratio * (255 - source[i + channel]!)) <= EDGE_TOLERANCE
        if (matches(r, 0) && matches(g, 1) && matches(b, 2)) {
          coverage = ratio
          r = source[i]!
          g = source[i + 1]!
          b = source[i + 2]!
        }
      }
    }
    const grey = r === g && g === b
    const key = grey ? r : 256 + (((r >> 2) << 12) | ((g >> 2) << 6) | (b >> 2))
    let out = known.get(key)
    if (!out) known.set(key, (out = themed(theme, grey ? [r / 255, r / 255, r / 255] : [(r >> 2) / 63, (g >> 2) / 63, (b >> 2) / 63]).map((channel) => channel * 255) as unknown as Rgb))
    for (let i = 0; i < 3; i++) rgba[at + i] = out[i]! * coverage + darkPaper[i]! * (1 - coverage)
  }
}
