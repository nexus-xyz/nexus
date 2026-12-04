/**
 * The timing of the app's opening (`opening.tsx`), as plain numbers in, plain numbers out. No React Native here, so
 * vitest runs it; the functions are worklets, so the UI thread runs them each frame.
 */

/** `t` from `from` to `to` mapped onto 0 to 1, held at the ends: a part of the opening that starts and finishes. */
export function stage(t: number, from: number, to: number): number {
  "worklet";
  return Math.min(1, Math.max(0, (t - from) / (to - from)));
}

/**
 * CSS `cubic-bezier(x1, y1, x2, y2)` at `t` (0 to 1), as the desktop's `motion::cubic_bezier`: the curve's x solved for
 * `t` by Newton's method, falling back to bisection, then its y.
 */
export function cubicBezier(x1: number, y1: number, x2: number, y2: number, t: number): number {
  "worklet";
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  const cx = 3 * x1;
  const bx = 3 * (x2 - x1) - cx;
  const ax = 1 - cx - bx;
  const cy = 3 * y1;
  const by = 3 * (y2 - y1) - cy;
  const ay = 1 - cy - by;
  const x = (s: number) => ((ax * s + bx) * s + cx) * s;
  const dx = (s: number) => (3 * ax * s + 2 * bx) * s + cx;
  let s = t;
  for (let i = 0; i < 8; i++) {
    const error = x(s) - t;
    if (Math.abs(error) < 1e-6) return ((ay * s + by) * s + cy) * s;
    const slope = dx(s);
    if (Math.abs(slope) < 1e-6) break;
    s -= error / slope;
  }
  let low = 0;
  let high = 1;
  s = t;
  for (let i = 0; i < 30; i++) {
    const value = x(s);
    if (Math.abs(value - t) < 1e-6) break;
    if (value < t) low = s;
    else high = s;
    s = (low + high) / 2;
  }
  return ((ay * s + by) * s + cy) * s;
}

/**
 * How lit layer `layer` of the mark's `layers` is `t` ms into the opening. The layers are listed rim first, as
 * `MARK_LAYERS` draws them, and light from the core out: the core starts at 0, each layer out `stagger` ms later, and
 * each takes `rise` ms, on an ease-out, as the desktop's breathing mark ripples.
 */
export function layerLight(layer: number, layers: number, t: number, stagger: number, rise: number): number {
  "worklet";
  const start = (layers - 1 - layer) * stagger;
  const p = stage(t, start, start + rise);
  return 1 - (1 - p) * (1 - p);
}
