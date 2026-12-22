/**
 * A bot's Facets look, copied from `crates/nexus-desktop-ui/src/facet.rs`.
 * The outline is the only thing that changes. One ink, no colour.
 */

const N = 11;
const WFAC = 0.7;
const EDGE = 0.12;
const PEAK = 0.3;
const CORE = 0.12;
const R0 = 96;
const VIEW = 94;
const BULGE = 0.32;
const DECAY = 0.7;
const STEPS = 8;
const TRIANGLE_NUDGE = 22;

export const LOOKS = ["triangle", "diamond", "pentagon", "orbit", "page", "lens"] as const;
export type LookKey = (typeof LOOKS)[number];
type Point = [number, number];

export const LOOK_LABELS: Record<LookKey, string> = {
  triangle: "Triangle",
  diamond: "Diamond",
  pentagon: "Pentagon",
  orbit: "Orbit",
  page: "Page",
  lens: "Lens",
};

const SIDES: Partial<Record<LookKey, number>> = { triangle: 3, diamond: 4, pentagon: 5 };

/** The avatar names Gateway may store, and the look each one draws. */
const LOOK_BY_NAME: Readonly<Record<string, LookKey>> = {
  triangle: "triangle",
  ice: "triangle",
  diamond: "diamond",
  apricot: "diamond",
  pentagon: "pentagon",
  mint: "pentagon",
  orbit: "orbit",
  iris: "orbit",
  page: "page",
  orchid: "page",
  lens: "lens",
};

/** The layers and the thinnest stroke, in pixels, for a mark up to `max` pixels. Checked in order. */
const CUTS: readonly { max: number; layers: number; minPx: number }[] = [
  { max: 20, layers: 3, minPx: 1 },
  { max: 32, layers: 4, minPx: 1 },
  { max: 56, layers: 6, minPx: 0.9 },
];

export function lookOf(avatar: string | null | undefined, id: string): LookKey {
  const parsed = avatar ? parseLook(avatar) : undefined;
  const hash = Array.from({ length: id.length }, (_, i) => i).reduce(
    (value, i) => Math.imul(value ^ id.charCodeAt(i), 16777619) >>> 0,
    2166136261,
  );
  return parsed ?? LOOKS[hash % LOOKS.length] ?? "triangle";
}

/** The first shape nobody has, else the one fewest bots have. */
export function nextLook(taken: readonly string[]): LookKey {
  const looks = taken.map((avatar) => parseLook(avatar)).filter((look): look is LookKey => !!look);
  const counts = LOOKS.map((look) => ({ look, count: looks.filter((item) => item === look).length }));
  return counts.reduce((best, item) => (item.count < best.count ? item : best), { look: "triangle" as LookKey, count: Number.POSITIVE_INFINITY }).look;
}

export function parseLook(avatar: string): LookKey | undefined {
  return LOOK_BY_NAME[avatar.trim().toLowerCase()];
}

export interface LookStroke {
  points: [number, number][];
  width: number;
  /** A point-up triangle sits low, so its outlines move up by this much. */
  nudge: number;
}

export function lookStrokes(look: LookKey, size: number): LookStroke[] {
  const [layers, minPx] = cut(size);
  const at = layerRings(look, layers);
  const unit = (2 * VIEW) / size;
  const thin = layers < N ? 0.45 : 1;
  const nudge = look === "triangle" ? TRIANGLE_NUDGE : 0;
  return Array.from({ length: layers }, (_, k) => k + 1).flatMap((i): LookStroke[] => {
    const ring = at[i];
    return ring ? [strokeOf(look, i, layers, at, ring, minPx * unit, thin, nudge)] : [];
  });
}

function strokeOf(
  look: LookKey,
  i: number,
  layers: number,
  at: readonly Point[],
  ring: Point,
  minWidth: number,
  thin: number,
  nudge: number,
): LookStroke {
  const inner = Math.min(i, layers - 1);
  const gap = (at[inner]?.[0] ?? 0) - (at[inner + 1]?.[0] ?? 0);
  const width = Math.max(gap * WFAC * weight(i, layers) * thin, minWidth);
  const sides = SIDES[look];
  const points = sides
    ? polygon(sides, ring[0], ring[1], Math.min(BULGE * DECAY ** ((i * N) / layers), 1))
    : smoothOutline(look, ring[0], ring[1]);
  return { points, width, nudge };
}

function cut(size: number): [number, number] {
  const hit = CUTS.find((item) => size <= item.max);
  return hit ? [hit.layers, hit.minPx] : [N, 0];
}

function nestRatio(): number {
  return Math.cos(Math.PI / 6) / Math.cos(Math.PI / 6 - (112 / 16) * (Math.PI / 180));
}

function smooth(x: number): number {
  const t = Math.min(1, Math.max(0, x));
  return t * t * (3 - 2 * t);
}

function weight(i: number, n: number): number {
  const u = (i - 1) / (Math.max(2, n) - 1);
  return u < PEAK ? EDGE + (1 - EDGE) * smooth(u / PEAK) : 1 - (1 - CORE) * smooth((u - PEAK) / (1 - PEAK));
}

function roundTiesEven(n: number): number {
  const floor = Math.floor(n);
  const diff = n - floor;
  return Math.abs(diff - 0.5) < 1e-9 ? (floor % 2 === 0 ? floor : floor + 1) : Math.round(n);
}

function layerRings(look: LookKey, n: number): Point[] {
  const ratio = nestRatio() ** (N / n);
  const sides = SIDES[look];
  const [turn, a0] = sides ? polygonAngles(sides, ratio) : smoothAngles(n);
  return Array.from({ length: n + 1 }, (_, i): Point => [R0 * ratio ** i, a0 + turn * i]);
}

function polygonAngles(sides: number, ratio: number): Point {
  const half = Math.PI / sides;
  return [half - Math.acos(Math.min(1, Math.cos(half) / ratio)), -Math.PI / 2];
}

function smoothAngles(n: number): Point {
  const turn = ((112 / 16 / 2) * Math.PI) / 180 * (N / n);
  return [turn, -turn * roundTiesEven(1 + PEAK * (n - 1))];
}

function polygon(k: number, r: number, a: number, bulge: number): Point[] {
  const corner = (i: number): Point => {
    const t = a + (Math.PI * 2 * i) / k;
    return [r * Math.cos(t), r * Math.sin(t)];
  };
  return Array.from({ length: k }, (_, i) => i).flatMap((i) => {
    const from = corner(i);
    const to = corner((i + 1) % k);
    return Array.from({ length: STEPS }, (_, s): Point => {
      const u = s / STEPS;
      const t = a + (Math.PI * 2 * (i + u)) / k;
      const c: Point = [from[0] + (to[0] - from[0]) * u, from[1] + (to[1] - from[1]) * u];
      const o: Point = [r * Math.cos(t), r * Math.sin(t)];
      return [c[0] + (o[0] - c[0]) * bulge, c[1] + (o[1] - c[1]) * bulge];
    });
  });
}

function orbitPoints(r: number): Point[] {
  return Array.from({ length: 48 }, (_, i): Point => {
    const t = (Math.PI * 2 * i) / 48;
    return [r * Math.cos(t), r * 0.64 * Math.sin(t)];
  });
}

function lensPoints(r: number): Point[] {
  const half = Array.from({ length: 24 }, (_, k): Point => {
    const t = (Math.PI * k) / 23;
    return [r * Math.cos(t), r * 0.42 * Math.sin(t)];
  });
  return [...half, ...half.map(([x, y]): Point => [-x, -y])];
}

function pagePoints(r: number): Point[] {
  const w = r * 0.7;
  const h = r;
  const rr = r * 0.24;
  const corners: [number, number, number][] = [[w, -h, -90], [w, h, 0], [-w, h, 90], [-w, -h, 180]];
  return corners.flatMap(([cx, cy, a0]) => Array.from({ length: 5 }, (_, k): Point => {
    const t = ((a0 + 22.5 * k) * Math.PI) / 180;
    return [cx - Math.sign(cx) * rr + rr * Math.cos(t), cy - Math.sign(cy) * rr + rr * Math.sin(t)];
  }));
}

/** The outline of each look that is not a polygon. Any other look draws the page. */
const OUTLINES: Partial<Record<LookKey, (r: number) => Point[]>> = { orbit: orbitPoints, lens: lensPoints };

function smoothOutline(look: LookKey, r: number, a: number): Point[] {
  const points = (OUTLINES[look] ?? pagePoints)(r);
  const sin = Math.sin(a);
  const cos = Math.cos(a);
  return points.map(([x, y]): Point => [x * cos - y * sin, x * sin + y * cos]);
}

export function lookPath(stroke: LookStroke): string {
  const moved = stroke.points.map(([x, y]): Point => [x, y + stroke.nudge]);
  const [first, ...rest] = moved;
  return first ? `M ${first[0]} ${first[1]} ${rest.map(([x, y]) => `L ${x} ${y}`).join(" ")} Z` : "";
}

export const LOOK_VIEW = VIEW;
