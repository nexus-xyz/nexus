// Pixel art twice as large without smoothing: Scale2x (EPX) rounds a diagonal edge where plain doubling would leave a
// stair, and keeps every colour of the art. A mask is only doubled: its values name parts, and must stay exactly them.

/** `pixels` (`w` by `h`, one RGBA word each) at twice the size by Scale2x. */
export function scale2x(pixels: Uint32Array, w: number, h: number): Uint32Array {
  const out = new Uint32Array(w * h * 4)
  const at = (x: number, y: number) => pixels[Math.min(h - 1, Math.max(0, y)) * w + Math.min(w - 1, Math.max(0, x))]!
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const [p, a, b, c, d] = [at(x, y), at(x, y - 1), at(x + 1, y), at(x - 1, y), at(x, y + 1)]
      const row = 2 * y * 2 * w + 2 * x
      out[row] = c === a && c !== d && a !== b ? a : p
      out[row + 1] = a === b && a !== c && b !== d ? b : p
      out[row + 2 * w] = d === c && d !== b && c !== a ? c : p
      out[row + 2 * w + 1] = b === d && b !== a && d !== c ? d : p
    }
  return out
}

/** `pixels` at twice the size, each pixel as a block of four. */
export function double(pixels: Uint32Array, w: number, h: number): Uint32Array {
  const out = new Uint32Array(w * h * 4)
  for (let y = 0; y < h * 2; y++) for (let x = 0; x < w * 2; x++) out[y * w * 2 + x] = pixels[(y >> 1) * w + (x >> 1)]!
  return out
}
