// A theme's background: a pixel scene the app draws itself from two images (the scene and its mask) and a few bounded
// numbers. A theme still holds no code and no address: the images are named by content hash (`sha256:` and 64
// lower-case hex digits), and the rules check only that syntax. The server validates the assets.
//
// `{ kind: "pixel-scene", scene, mask, size: [w, h], horizon, sky: [colour, ...], clouds, wind }`, every field
// required, nothing else allowed.
import { type Json, type JsonObject, get, isObject } from "./json";
import { Refusal } from "./refusal";
import { asciiLower } from "./text";

/** The one kind of background so far. */
export const KIND = "pixel-scene";
/** The keys a background holds, all of them required. */
export const KEYS = ["kind", "scene", "mask", "size", "horizon", "sky", "clouds", "wind"] as const;
/** The art's width and height in pixels, before any scaling. */
export const WIDTH_MIN = 64;
export const WIDTH_MAX = 512;
export const HEIGHT_MIN = 64;
export const HEIGHT_MAX = 288;
/** The share of the height where the sky meets the land. */
export const HORIZON_MIN = 0.2;
export const HORIZON_MAX = 0.8;
/** How many sky colours, from the top of the sky to the horizon. */
export const SKY_MIN = 2;
export const SKY_MAX = 6;
/** Art pixels per second the cloud layer slides. */
export const CLOUDS_MAX = 4;
/** How strongly the grass sways. */
export const WIND_MAX = 1;

/** A pixel scene, as checked. Sky colours are `#rrggbb`, lower case, top of the sky first. */
export type Background = {
  scene: string;
  mask: string;
  size: [number, number];
  horizon: number;
  sky: string[];
  clouds: number;
  wind: number;
};

const ASSET = /^sha256:[0-9a-f]{64}$/;
const SKY_COLOUR = /^#[0-9A-Fa-f]{6}$/;

/** An asset reference: `sha256:` and 64 lower-case hex digits. */
export const assetOk = (text: string): boolean => ASSET.test(text);

function asset(object: JsonObject, key: string): string | Refusal {
  const value = get(object, key);
  return typeof value === "string" && assetOk(value) ? value : new Refusal("bad_asset", key);
}

function number(object: JsonObject, key: string, min: number, max: number, code: string): number | Refusal {
  const value = get(object, key);
  // `+ 0`: `-0` reads as `0`, as the Rust crate stores it.
  return typeof value === "number" && value >= min && value <= max ? value + 0 : new Refusal(code, key);
}

/** A whole number from `min` to `max` (Rust's `as_u64`, then the range). */
const whole = (value: Json | undefined, min: number, max: number): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;

function size(value: Json | undefined): [number, number] | Refusal {
  if (!Array.isArray(value) || value.length !== 2) return new Refusal("bad_size", "size");
  const [width, height] = value;
  return whole(width, WIDTH_MIN, WIDTH_MAX) && whole(height, HEIGHT_MIN, HEIGHT_MAX)
    ? [width + 0, height + 0]
    : new Refusal("bad_size", "size");
}

function sky(value: Json | undefined): string[] | Refusal {
  if (!Array.isArray(value) || value.length < SKY_MIN || value.length > SKY_MAX) return new Refusal("bad_sky", "sky");
  const colours: string[] = [];
  for (const [at, colour] of value.entries()) {
    if (typeof colour !== "string" || !SKY_COLOUR.test(colour)) return new Refusal("bad_sky", `sky.${at}`);
    colours.push(asciiLower(colour));
  }
  return colours;
}

/**
 * A background from untrusted JSON, or the first reason it is not one: `bad_background` (not an object, an unknown
 * field, a kind other than `KIND`), then each field in `KEYS` order: `bad_asset`, `bad_size`, `bad_horizon`, `bad_sky`,
 * `bad_motion`. A missing field is refused as a wrong one.
 */
export function parseBackground(value: Json): Background | Refusal {
  if (!isObject(value)) return new Refusal("bad_background");
  const extra = Object.keys(value).find((key) => !(KEYS as readonly string[]).includes(key));
  if (extra !== undefined) return new Refusal("bad_background", extra);
  if (get(value, "kind") !== KIND) return new Refusal("bad_background", "kind");
  const scene = asset(value, "scene");
  if (scene instanceof Refusal) return scene;
  const mask = asset(value, "mask");
  if (mask instanceof Refusal) return mask;
  const dimensions = size(get(value, "size"));
  if (dimensions instanceof Refusal) return dimensions;
  const horizon = number(value, "horizon", HORIZON_MIN, HORIZON_MAX, "bad_horizon");
  if (horizon instanceof Refusal) return horizon;
  const colours = sky(get(value, "sky"));
  if (colours instanceof Refusal) return colours;
  const clouds = number(value, "clouds", 0, CLOUDS_MAX, "bad_motion");
  if (clouds instanceof Refusal) return clouds;
  const wind = number(value, "wind", 0, WIND_MAX, "bad_motion");
  if (wind instanceof Refusal) return wind;
  return { scene, mask, size: dimensions, horizon, sky: colours, clouds, wind };
}

/** The background as the server stores it, rebuilt from the parsed values in `KEYS` order. */
export function backgroundJson(background: Background): JsonObject {
  return {
    kind: KIND,
    scene: background.scene,
    mask: background.mask,
    size: [...background.size],
    horizon: background.horizon,
    sky: [...background.sky],
    clouds: background.clouds,
    wind: background.wind,
  };
}
