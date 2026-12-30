import { COLOUR_FROM, COLOUR_FULL, EDGE_TOLERANCE, INK, INK_CURVE, LIFT_FLOOR, LIFT_RANGE, oklab, PAPER, type PageTheme, recolour, rgbOf } from './theme'

const three = (values: readonly number[]) => `vec3(${values.map((value) => value.toFixed(6)).join(', ')})`
/** `themed` for the graphics card. */
export const shader = (theme: PageTheme) => `#version 300 es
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
  vec3 o = mix(${three(oklab(rgbOf(PAPER[theme])))}, ${three(oklab(rgbOf(INK[theme])))}, ${theme === 'dark' ? `pow(clamp(1.0 - l, 0.0, 1.0), ${INK_CURVE})` : 'clamp(1.0 - l, 0.0, 1.0)'});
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

/** Consume the result before another page reuses the card. */
export function shade(canvas: HTMLCanvasElement | ImageBitmap, theme: PageTheme, consume: (result: OffscreenCanvas) => void) {
  if (typeof OffscreenCanvas === 'undefined') return false
  const { width, height } = canvas
  const on = takeCard()
  if (!on || Math.max(width, height) > on.gl.getParameter(on.gl.MAX_TEXTURE_SIZE)) return false
  const use = program(on, theme)
  if (!use) return false
  const { gl } = on
  try {
    on.canvas.width = width
    on.canvas.height = height
    gl.viewport(0, 0, width, height)
    gl.useProgram(use)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvas)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
    if (gl.isContextLost() || gl.getError() !== gl.NO_ERROR) return false
    consume(on.canvas)
    return true
  } finally {
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    on.canvas.width = on.canvas.height = 1
  }
}

// pdf.js already owns the 2D context, so it cannot become a bitmaprenderer.
export function replacePage(canvas: HTMLCanvasElement, image: OffscreenCanvas | ImageBitmap) {
  const context = canvas.getContext('2d')
  if (!context) return
  context.save()
  try {
    context.resetTransform()
    context.globalCompositeOperation = 'copy'
    context.drawImage(image, 0, 0)
  } finally {
    context.restore()
  }
}

export function paint(canvas: HTMLCanvasElement, theme: PageTheme): void {
  const { width, height } = canvas
  if (theme === 'light' || !width || !height) return
  const context = canvas.getContext('2d')
  if (!context || shade(canvas, theme, (image) => replacePage(canvas, image))) return
  const image = context.getImageData(0, 0, width, height)
  recolour(theme, image.data, width)
  context.putImageData(image, 0, 0)
}
