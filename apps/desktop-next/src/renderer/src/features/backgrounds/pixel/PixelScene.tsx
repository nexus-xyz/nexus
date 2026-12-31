import { useEffect, useRef } from 'react'
import { double, scale2x } from './scale2x'
import { Trail } from './pointer'
import type { PixelSceneBackground } from './scene'
import { FRAGMENT, K, rgb, VERTEX } from './shader'

const FPS = 60
/**
 * The canvas is at most this wide. Up to it, a canvas pixel is a CSS pixel, so art pixels keep whole, even edges on an
 * ultrawide window too; past it the canvas is drawn bigger, still without smoothing.
 */
const MAX_WIDTH = 3840

/** An image's pixels, one RGBA word each, or null when it is not `w` by `h`. */
async function pixelsOf(src: string, w: number, h: number): Promise<Uint32Array | null> {
  const image = new Image()
  image.src = src
  await image.decode()
  if (image.naturalWidth !== w || image.naturalHeight !== h) return null
  const canvas = new OffscreenCanvas(w, h)
  const context = canvas.getContext('2d', { willReadFrequently: true })
  if (!context) return null
  context.drawImage(image, 0, 0)
  return new Uint32Array(context.getImageData(0, 0, w, h).data.buffer)
}

/**
 * A theme's pixel scene, drawn by this app's own shader (shader.ts) from its two images (`data:` URLs). It stands still
 * unless `moving`, and draws no more than 60 frames a second. `failed`: an image is not what the scene says, or this
 * computer can't draw it; the caller shows something else.
 */
export function PixelScene({ scene, images, moving, failed }: { scene: PixelSceneBackground; images: { scene: string; mask: string }; moving: boolean; failed(): void }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const go = useRef(moving)
  const wake = useRef<() => void>(undefined)
  const fail = useRef(failed)
  useEffect(() => {
    fail.current = failed
  }, [failed])

  useEffect(() => {
    go.current = moving
    wake.current?.()
  }, [moving])

  useEffect(() => {
    const el = canvas.current!
    const gl = el.getContext('webgl', { antialias: false, premultipliedAlpha: false, alpha: false, powerPreference: 'low-power' })
    if (!gl) return void fail.current()
    const [w, h] = scene.size
    let stopped = false
    let ready = false
    let frame = 0
    const program = gl.createProgram()!
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
      const shader = gl.createShader(type)!
      gl.shaderSource(shader, source)
      gl.compileShader(shader)
      gl.attachShader(program, shader)
    }
    gl.linkProgram(program)
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return void fail.current()
    gl.useProgram(program)
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW)
    const p = gl.getAttribLocation(program, 'p')
    gl.enableVertexAttribArray(p)
    gl.vertexAttribPointer(p, 2, gl.FLOAT, false, 0, 0)
    const where = (name: string) => gl.getUniformLocation(program, name)
    const [time, screen] = [where('t'), where('screen')]
    gl.uniform2f(where('size'), w * K, h * K)
    gl.uniform1f(where('horizon'), scene.horizon)
    gl.uniform1f(where('clouds'), scene.clouds)
    gl.uniform1f(where('wind'), scene.wind)
    gl.uniform1f(where('skyn'), scene.sky.length)
    gl.uniform3fv(where('skyc'), new Float32Array([...scene.sky, ...Array<string>(6 - scene.sky.length).fill(scene.sky.at(-1)!)].flatMap(rgb)))

    const texture = (pixels: Uint32Array, unit: number, name: string) => {
      gl.activeTexture(gl.TEXTURE0 + unit)
      gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w * K, h * K, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(pixels.buffer))
      for (const [key, value] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]] as const) gl.texParameteri(gl.TEXTURE_2D, key, value)
      gl.uniform1i(where(name), unit)
    }

    // The pointer leans the grass along its path, wherever it is over the window; not while the scene stands still.
    const trail = new Trail()
    const trailAt = where('trail')
    const onMove = (e: PointerEvent) => {
      if (!go.current) return
      const r = el.getBoundingClientRect()
      if (!r.width || !r.height) return
      trail.move(((e.clientX - r.left) * el.width) / r.width, ((e.clientY - r.top) * el.height) / r.height, performance.now(), el.width)
    }
    const onLeave = () => trail.leave()
    window.addEventListener('pointermove', onMove, { passive: true })
    document.documentElement.addEventListener('pointerleave', onLeave, { passive: true })

    const start = performance.now()
    let last = 0
    const draw = (now: number) => {
      if (!ready) return
      if (!go.current) trail.clear()
      gl.uniform4fv(trailAt, go.current ? trail.pack(now) : trail.packed)
      gl.uniform1f(time, (now - start) / 1000)
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4)
    }
    const fit = () => {
      const k = Math.min(1, MAX_WIDTH / Math.max(1, el.clientWidth))
      const [cw, ch] = [Math.max(1, Math.round(el.clientWidth * k)), Math.max(1, Math.round(el.clientHeight * k))]
      if (el.width === cw && el.height === ch) return
      el.width = cw
      el.height = ch
      gl.viewport(0, 0, cw, ch)
      gl.uniform2f(screen, cw, ch)
      draw(performance.now())
    }
    const sizes = new ResizeObserver(fit)
    sizes.observe(el)
    fit()

    const tick = (now: number) => {
      if (stopped) return
      if (!go.current) return void (frame = 0)
      frame = requestAnimationFrame(tick)
      if (now - last < 1000 / FPS - 2) return
      last = now
      draw(now)
    }
    wake.current = () => {
      if (!stopped && go.current && !frame) frame = requestAnimationFrame(tick)
    }

    void Promise.all([pixelsOf(images.scene, w, h), pixelsOf(images.mask, w, h)]).then(
      ([art, mask]) => {
        if (stopped) return
        if (!art || !mask) return fail.current()
        texture(scale2x(art, w, h), 0, 'art')
        texture(double(mask, w, h), 1, 'mask')
        ready = true
        el.dataset.ready = ''
        draw(performance.now())
        wake.current?.()
      },
      () => !stopped && fail.current(),
    )
    return () => {
      stopped = true
      sizes.disconnect()
      window.removeEventListener('pointermove', onMove)
      document.documentElement.removeEventListener('pointerleave', onLeave)
      cancelAnimationFrame(frame)
      gl.getExtension('WEBGL_lose_context')?.loseContext()
    }
  }, [scene, images])

  return <canvas ref={canvas} data-pixel-scene className="absolute inset-0 size-full [image-rendering:pixelated]" />
}
