// Colours as themes write them, and how readable text on a surface is (WCAG 2.2).
//
// Two syntaxes: a catalog manifest takes hex only (`parse`); a theme kept on the account also takes the short hex
// forms, `rgb()`/`rgba()` and `oklch()` (`parseCss`). Either way a colour is held as whole sRGB bytes and an alpha of
// whole 1/255 steps, the form `toHex` writes back, so every app measures the colour the server stores.
import { asciiLower, chars, isAsciiHex, isWhite, trim } from "./text";

/** A colour, each channel from 0 to 1, in whole steps of 1/255. */
export type Rgba = { r: number; g: number; b: number; a: number };

/** `0xrrggbb`, opaque. */
export function rgb(hex: number): Rgba {
  return { r: ((hex >>> 16) & 255) / 255, g: ((hex >>> 8) & 255) / 255, b: (hex & 255) / 255, a: 1 };
}

/** `#rrggbb` or `#rrggbbaa`, in any case. Nothing else: no names, no `rgb()`, no shorthand. */
export function parse(text: string): Rgba | null {
  if (!/^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(text)) return null;
  const pair = (at: number) => parseInt(text.slice(at, at + 2), 16) / 255;
  return { r: pair(1), g: pair(3), b: pair(5), a: text.length === 9 ? pair(7) : 1 };
}

/** The longest colour text read; longer is refused before any pattern runs. */
const MAX_TEXT = 80;

/** A channel of 0 to 255, clamped and rounded to a whole byte. */
const byte = (n: number): number => Math.round(Math.min(255, Math.max(0, n)));

function fromChannels(r: number, g: number, b: number, a: number): Rgba {
  return { r: byte(r) / 255, g: byte(g) / 255, b: byte(b) / 255, a: byte(Math.min(1, Math.max(0, a)) * 255) / 255 };
}

const alpha = ([n, percent]: [number, boolean]): number => (percent ? n / 100 : n);

/**
 * A reader over colour text, for the server's patterns:
 * `rgba?\(\s*N%?\s*(,\s*|\s+)N%?\s*(,\s*|\s+)N%?\s*((,|/)\s*N%?\s*)?\)` and
 * `oklch\(\s*N%?\s+N\s+N(deg)?\s*(/\s*N%?\s*)?\)`, where `N` is `[+-]?(\d+\.?\d*|\.\d+)`, letters in any case.
 */
class Scan {
  private at = 0;
  constructor(private readonly text: string) {}

  /** Skips white space; whether there was any. */
  space(): boolean {
    const before = this.at;
    while (this.at < this.text.length && isWhite(this.text[this.at]!)) this.at++;
    return this.at > before;
  }

  eat(c: string): boolean {
    if (this.text[this.at] !== c) return false;
    this.at++;
    return true;
  }

  /** `word` in any case (a pattern's `(?i)`, which also takes the Kelvin sign for `k`). */
  word(word: string): boolean {
    let at = this.at;
    for (const want of word) {
      const code = this.text.codePointAt(at);
      if (code === undefined) return false;
      const c = String.fromCodePoint(code);
      if (asciiLower(c) !== want && !(want === "k" && c === "\u{212a}")) return false;
      at += c.length;
    }
    this.at = at;
    return true;
  }

  /** `N`, then whether a `%` follows it. */
  number(): [number, boolean] | null {
    const start = this.at;
    const digits = (from: number) => /^[0-9]*/.exec(this.text.slice(from))![0].length;
    let at = start + (this.text[start] === "+" || this.text[start] === "-" ? 1 : 0);
    const whole = digits(at);
    at += whole;
    if (this.text[at] === ".") {
      const fraction = digits(at + 1);
      if (whole === 0 && fraction === 0) return null;
      at += 1 + fraction;
    } else if (whole === 0) {
      return null;
    }
    const n = Number(this.text.slice(start, at));
    this.at = at;
    if (!Number.isFinite(n)) return null;
    return [n, this.eat("%")];
  }

  /** The closing `)`, and nothing after it. */
  close(): boolean {
    return this.eat(")") && this.at === this.text.length;
  }
}

/** `rgb()` or `rgba()`: three channels of 0 to 255 or percentages, by commas or spaces, an optional alpha. */
function rgbFunction(value: string): Rgba | null {
  const scan = new Scan(value);
  if (!scan.word("rgb")) return null;
  scan.word("a");
  if (!scan.eat("(")) return null;
  scan.space();
  const channels = [0, 0, 0];
  for (let at = 0; at < 3; at++) {
    const read = scan.number();
    if (!read) return null;
    channels[at] = read[1] ? (read[0] / 100) * 255 : read[0];
    if (at < 2) {
      const spaced = scan.space();
      if (scan.eat(",")) scan.space();
      else if (!spaced) return null;
    }
  }
  scan.space();
  let a = 1;
  if (scan.eat(",") || scan.eat("/")) {
    scan.space();
    const read = scan.number();
    if (!read) return null;
    a = alpha(read);
    scan.space();
  }
  return scan.close() ? fromChannels(channels[0]!, channels[1]!, channels[2]!, a) : null;
}

/** `oklch()`: lightness 0 to 1 or a percentage, chroma up to 0.5, a hue (optionally in `deg`), an optional alpha. */
function oklch(value: string): Rgba | null {
  const scan = new Scan(value);
  if (!scan.word("oklch") || !scan.eat("(")) return null;
  scan.space();
  const l = scan.number();
  if (!l) return null;
  const lightness = l[0] / (l[1] ? 100 : 1);
  if (!scan.space()) return null;
  const chroma = scan.number();
  if (!chroma || chroma[1] || !scan.space()) return null;
  const hue = scan.number();
  if (!hue || hue[1]) return null;
  scan.word("deg");
  scan.space();
  let a = 1;
  if (scan.eat("/")) {
    scan.space();
    const read = scan.number();
    if (!read) return null;
    a = alpha(read);
    scan.space();
  }
  if (!scan.close() || !(lightness >= 0 && lightness <= 1) || !(chroma[0] >= 0 && chroma[0] <= 0.5)) return null;
  const [r, g, b] = oklchToSrgb(lightness, chroma[0], hue[0]);
  return fromChannels(r, g, b, a);
}

/**
 * A colour as a theme kept on the account may write it: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`/`rgba()` or
 * `oklch()`. Surrounding spaces are ignored; anything else is refused.
 */
export function parseCss(text: string): Rgba | null {
  if (chars(text).length > MAX_TEXT) return null;
  const value = trim(text);
  if (value.startsWith("#")) {
    let digits = value.slice(1);
    if (![3, 4, 6, 8].includes(digits.length) || !isAsciiHex(digits)) return null;
    if (digits.length <= 4) digits = [...digits].map((c) => c + c).join("");
    const pair = (at: number) => parseInt(digits.slice(at, at + 2), 16);
    return fromChannels(pair(0), pair(2), pair(4), digits.length === 8 ? pair(6) / 255 : 1);
  }
  return rgbFunction(value) ?? oklch(value);
}

/** OKLCH to sRGB bytes (0 to 255, rounded), out-of-gamut channels clamped. `x * x * x` is Rust's `powi(3)`. */
function oklchToSrgb(lightness: number, chroma: number, hue: number): [number, number, number] {
  const angle = hue * (Math.PI / 180);
  const a = chroma * Math.cos(angle);
  const b = chroma * Math.sin(angle);
  const cube = (x: number) => x * x * x;
  const l = cube(lightness + 0.3963377774 * a + 0.2158037573 * b);
  const m = cube(lightness - 0.1055613458 * a - 0.0638541728 * b);
  const s = cube(lightness - 0.0894841775 * a - 1.291485548 * b);
  const encode = (v: number) => {
    const x = Math.min(1, Math.max(0, v));
    return byte(255 * (x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055));
  };
  return [
    encode(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    encode(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    encode(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ];
}

/** Lower-case hex, with an alpha pair only when the colour is see-through: the one form a theme is stored in. */
export function toHex(colour: Rgba): string {
  const pair = (n: number) => byte(n * 255).toString(16).padStart(2, "0");
  return `#${pair(colour.r)}${pair(colour.g)}${pair(colour.b)}${colour.a < 1 ? pair(colour.a) : ""}`;
}

/** `top` with its alpha laid over `base`, opaque. */
export function over(top: Rgba, base: Rgba): Rgba {
  const mix = (a: number, b: number) => a * top.a + b * (1 - top.a);
  return { r: mix(top.r, base.r), g: mix(top.g, base.g), b: mix(top.b, base.b), a: 1 };
}

/** WCAG relative luminance of an opaque colour. */
export function luminance(colour: Rgba): number {
  const linear = (c: number) => (c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
  return 0.2126 * linear(colour.r) + 0.7152 * linear(colour.g) + 0.0722 * linear(colour.b);
}

/** WCAG contrast between two opaque colours, from 1 to 21. */
export function contrast(a: Rgba, b: Rgba): number {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

/** Contrast of `text` on `surface` as a page shows them: the surface laid over white, the text over that surface. */
export function contrastOverWhite(text: Rgba, surface: Rgba): number {
  const ground = over(surface, rgb(0xffffff));
  return contrast(over(text, ground), ground);
}

/** The least contrast text needs (WCAG 2.2 AA, normal text). */
export const MIN_CONTRAST = 4.5;

/** `ratio` with `places` decimals, ties to even on its exact value, as Rust's `{:.N}` writes it. */
export function fixed(ratio: number, places: number): string {
  const exact = ratio.toFixed(60); // ratios lie in [1, 21]: 60 decimals are the double's exact value
  const point = exact.indexOf(".");
  const kept = exact.slice(0, point + 1 + places);
  const rest = exact.slice(point + 1 + places);
  const half = rest.replace(/0+$/, "");
  const lastDigit = Number(kept.replace(".", "").slice(-1));
  const up = half > "5" || (half === "5" && lastDigit % 2 === 1);
  if (!up) return places === 0 ? kept.slice(0, -1) : kept;
  const scaled = BigInt(kept.replace(".", "")) + 1n;
  const digits = scaled.toString().padStart(places + 1, "0");
  return places === 0 ? digits : `${digits.slice(0, -places)}.${digits.slice(-places)}`;
}
