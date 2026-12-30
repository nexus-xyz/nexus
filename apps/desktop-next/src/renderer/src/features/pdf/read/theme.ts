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
export const LIFT_FLOOR = 0.35
export const LIFT_RANGE = 0.5

/** `rgb`, each 0 to 1, on the theme's paper. */
export function themed(theme: PageTheme, rgb: Rgb): Rgb {
  if (theme === 'light') return rgb
  const [l, a, b] = oklab(rgb)
  const [paper, ink] = [oklab(rgbOf(PAPER[theme])), oklab(rgbOf(INK[theme]))]
  const inked = clamp(1 - l)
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

const LINEAR = Float64Array.from({ length: 256 }, (_, value) => linear(value / 255))
const KNOWN = 1 << 15
// What a place holds is the colour it was for, and one more: 0 is free.
const keys = new Uint32Array(KNOWN)
const values = new Uint8ClampedArray(KNOWN * 3)
let knownFor: PageTheme = 'light'

/**
 * `rgba`, eight bits a channel, on the theme's paper: `themed` for every pixel of a page, without its arrays. A page is
 * mostly runs of one colour, and a picture comes back to colours that it had: those are looked up.
 */
export function recolour(theme: PageTheme, rgba: Uint8ClampedArray): void {
  if (theme === 'light') return
  const [paper, ink] = [oklab(rgbOf(PAPER[theme])), oklab(rgbOf(INK[theme]))]
  const dark = theme === 'dark'
  const chroma = dark ? 0.85 : 1
  if (knownFor !== theme) keys.fill(0)
  knownFor = theme
  for (let at = 0; at < rgba.length; at += 4) {
    const key = ((rgba[at]! << 16) | (rgba[at + 1]! << 8) | rgba[at + 2]!) + 1
    const place = Math.imul(key, 0x9e3779b1) >>> 17
    if (keys[place] !== key) {
      const [r, g, b] = [LINEAR[rgba[at]!]!, LINEAR[rgba[at + 1]!]!, LINEAR[rgba[at + 2]!]!]
      const x = Math.cbrt(0.41222146 * r + 0.53633255 * g + 0.051445995 * b)
      const y = Math.cbrt(0.2119035 * r + 0.6806995 * g + 0.10739696 * b)
      const z = Math.cbrt(0.08830246 * r + 0.28171885 * g + 0.6299787 * b)
      const light = 0.21045426 * x + 0.7936178 * y - 0.004072047 * z
      const green = 1.9779985 * x - 2.4285922 * y + 0.4505937 * z
      const blue = 0.025904037 * x + 0.78277177 * y - 0.80867577 * z
      const inked = clamp(1 - light)
      let l = paper[0] + (ink[0] - paper[0]) * inked
      let p = paper[1] + (ink[1] - paper[1]) * inked + green * chroma
      let q = paper[2] + (ink[2] - paper[2]) * inked + blue * chroma
      if (dark) {
        const t = clamp((Math.sqrt(green * green + blue * blue) - COLOUR_FROM) / (COLOUR_FULL - COLOUR_FROM))
        const weight = t * t * (3 - 2 * t)
        l += (LIFT_FLOOR + LIFT_RANGE * clamp(light) - l) * weight
        p += (green * chroma - p) * weight
        q += (blue * chroma - q) * weight
      }
      const u = (l + 0.39633778 * p + 0.21580376 * q) ** 3
      const v = (l - 0.105561346 * p - 0.06385417 * q) ** 3
      const w = (l - 0.08948418 * p - 1.2914855 * q) ** 3
      keys[place] = key
      values[place * 3] = 255 * gamma(4.0767417 * u - 3.3077116 * v + 0.23096994 * w)
      values[place * 3 + 1] = 255 * gamma(-1.268438 * u + 2.6097574 * v - 0.34131938 * w)
      values[place * 3 + 2] = 255 * gamma(-0.0041960863 * u - 0.7034186 * v + 1.7076147 * w)
    }
    rgba[at] = values[place * 3]!
    rgba[at + 1] = values[place * 3 + 1]!
    rgba[at + 2] = values[place * 3 + 2]!
  }
}
