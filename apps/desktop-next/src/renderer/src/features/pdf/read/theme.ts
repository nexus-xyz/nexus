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
const COLOUR_FROM = 0.012
const COLOUR_FULL = 0.045
const LIFT_FLOOR = 0.35
const LIFT_RANGE = 0.5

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

// A coloured stroke has already been blended with white at its edge. Look for paper and
// a stronger sample of the same ink next to it. A flat pale fill has no such neighbour.
const EDGE_TOLERANCE = 3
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

const three = (values: Rgb) => `vec3(${values.map((value) => value.toFixed(6)).join(', ')})`
/** `themed` for the graphics card. */
const shader = (theme: PageTheme) => `#version 300 es
precision highp float;
uniform sampler2D page;
in vec2 at;
out vec4 colour;
vec3 linear(vec3 c) { return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c)); }
vec3 gamma(vec3 c) { return mix(c * 12.92, 1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c)); }
void main() {
  vec3 sampleRgb = texture(page, at).rgb;
  float coverage = 1.0;
  ${theme === 'dark' ? `if (sampleRgb.r != sampleRgb.g || sampleRgb.g != sampleRgb.b) {
    vec2 pixel = 1.0 / vec2(textureSize(page, 0));
    vec3 ink = 1.0 - sampleRgb;
    float depth = max(ink.r, max(ink.g, ink.b));
    float strongest = depth;
    bool paper = false;
    const vec2 directions[4] = vec2[4](vec2(-1,0), vec2(1,0), vec2(0,-1), vec2(0,1));
    for (int i = 0; i < 4; i++) {
      vec3 next = 1.0 - textureLod(page, at + directions[i] * pixel, 0.0).rgb;
      float amount = max(next.r, max(next.g, next.b));
      paper = paper || amount == 0.0;
      if (amount > strongest) { strongest = amount; ink = next; }
    }
    float ratio = depth / strongest;
    if (paper && all(lessThanEqual(abs(1.0 - sampleRgb - ratio * ink), vec3(${EDGE_TOLERANCE}.0 / 255.0)))) {
      sampleRgb = 1.0 - ink;
      coverage = ratio;
    }
  }` : ''}
  vec3 c = linear(sampleRgb);
  vec3 lms = pow(max(vec3(dot(c, vec3(0.41222146, 0.53633255, 0.051445995)), dot(c, vec3(0.2119035, 0.6806995, 0.10739696)), dot(c, vec3(0.08830246, 0.28171885, 0.6299787))), vec3(0.0)), vec3(1.0 / 3.0));
  float l = dot(lms, vec3(0.21045426, 0.7936178, -0.004072047));
  vec2 ab = vec2(dot(lms, vec3(1.9779985, -2.4285922, 0.4505937)), dot(lms, vec3(0.025904037, 0.78277177, -0.80867577)));
  vec3 o = mix(${three(oklab(rgbOf(PAPER[theme])))}, ${three(oklab(rgbOf(INK[theme])))}, clamp(1.0 - l, 0.0, 1.0));
  ${
    theme === 'dark'
      ? `vec2 own = ab * 0.85;
  float weight = smoothstep(${COLOUR_FROM}, ${COLOUR_FULL}, length(ab));
  o = mix(vec3(o.x, o.yz + own), vec3(${LIFT_FLOOR} + ${LIFT_RANGE} * clamp(l, 0.0, 1.0), own), weight);`
      : 'o.yz += ab;'
  }
  vec3 back = vec3(o.x + 0.39633778 * o.y + 0.21580376 * o.z, o.x - 0.105561346 * o.y - 0.06385417 * o.z, o.x - 0.08948418 * o.y - 1.2914855 * o.z);
  back = back * back * back;
  vec3 lifted = clamp(gamma(vec3(dot(back, vec3(4.0767417, -3.3077116, 0.23096994)), dot(back, vec3(-1.268438, 2.6097574, -0.34131938)), dot(back, vec3(-0.0041960863, -0.7034186, 1.7076147)))), 0.0, 1.0);
  colour = vec4(mix(${three(rgbOf(PAPER.dark))}, lifted, coverage), 1.0);
}`

interface Card {
  canvas: OffscreenCanvas
  gl: WebGL2RenderingContext
  programs: Partial<Record<PageTheme, WebGLProgram>>
}
let card: Card | null | undefined

function takeCard(): Card | null {
  if (card && !card.gl.isContextLost()) return card
  const canvas = new OffscreenCanvas(1, 1)
  const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false })
  if (!gl) return (card = null)
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
  for (const name of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, name, gl.NEAREST)
  for (const name of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, name, gl.CLAMP_TO_EDGE)
  return (card = { canvas, gl, programs: {} })
}

function program({ gl, programs }: Card, theme: PageTheme): WebGLProgram | undefined {
  const known = programs[theme]
  if (known) return known
  const made = gl.createProgram()
  const parts = [
    [gl.VERTEX_SHADER, `#version 300 es
out vec2 at;
void main() { at = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0; gl_Position = vec4(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0); }`],
    [gl.FRAGMENT_SHADER, shader(theme)],
  ] as const
  for (const [kind, source] of parts) {
    const one = gl.createShader(kind)!
    gl.shaderSource(one, source)
    gl.compileShader(one)
    gl.attachShader(made, one)
  }
  gl.linkProgram(made)
  if (!gl.getProgramParameter(made, gl.LINK_STATUS)) return
  return (programs[theme] = made)
}

/** Puts a drawn page on the theme's paper, in place. */
export function paint(canvas: HTMLCanvasElement, theme: PageTheme): void {
  const { width, height } = canvas
  const context = canvas.getContext('2d')
  if (theme === 'light' || !context || !width || !height) return
  const on = takeCard()
  const use = on && Math.max(width, height) <= on.gl.getParameter(on.gl.MAX_TEXTURE_SIZE) ? program(on, theme) : undefined
  context.save()
  context.resetTransform()
  if (on && use) {
    const { gl } = on
    on.canvas.width = width
    on.canvas.height = height
    gl.viewport(0, 0, width, height)
    gl.useProgram(use)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvas)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
    context.globalCompositeOperation = 'copy'
    context.drawImage(on.canvas, 0, 0)
    // A large page is not kept twice.
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    on.canvas.width = on.canvas.height = 1
  } else {
    const image = context.getImageData(0, 0, width, height)
    recolour(theme, image.data, width)
    context.putImageData(image, 0, 0)
  }
  context.restore()
}
