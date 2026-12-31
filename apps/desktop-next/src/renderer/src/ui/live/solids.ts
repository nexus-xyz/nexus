// Which 3D icon an agent at work shows. Apart from ./geometry.ts, which draws them: a session's page names one with the
// page itself, and the drawing comes when a mark is first shown (./LiveMark.tsx).

/**
 * A 3D icon for an agent at work while the model generates, one of three:
 * - depth: the mark's 11 layers stand apart in depth, rim in front and core behind, so the mark becomes the tunnel it
 *   draws. The stack precesses, its axis circling 22° off the line of sight every 6 s, while the layers keep their 14 s
 *   turn.
 * - globe: a wire sphere on a tilted axis, turning once in 8 s.
 * - gyro: three of the mark's layers, each turning on its own axis.
 */
export type Solid = 'depth' | 'globe' | 'gyro'
export const SOLIDS: readonly Solid[] = ['depth', 'globe', 'gyro']

/** One of the three for `seed`, spread evenly: give a turn's identity, so the icon holds for the turn and changes with
 *  the next. */
export function pickSolid(seed: string): Solid {
  // FNV-1a, then SplitMix32's finaliser: neighbouring seeds (turn 4, turn 5) land far apart.
  let z = 0x811c9dc5
  for (let at = 0; at < seed.length; at++) z = Math.imul(z ^ seed.charCodeAt(at), 0x01000193)
  z = Math.imul(z ^ (z >>> 16), 0x85ebca6b)
  z = Math.imul(z ^ (z >>> 13), 0xc2b2ae35)
  z ^= z >>> 16
  return SOLIDS[(z >>> 0) % 3]!
}
