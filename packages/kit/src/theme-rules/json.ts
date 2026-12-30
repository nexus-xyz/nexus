// JSON values as the rules read them, and the text forms the Rust crate (crates/nexus-theme-rules) gives them.

export type Json = null | boolean | number | string | Json[] | JsonObject;
export type JsonObject = { [key: string]: Json };

export function isObject(value: unknown): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** `object[key]`, own keys only: `__proto__` or `toString` is never inherited. */
export function get(object: JsonObject, key: string): Json | undefined {
  return Object.prototype.hasOwnProperty.call(object, key) ? object[key] : undefined;
}

/** `value[key]` when `value` is an object (serde's `Value::get`). */
export function field(value: Json | undefined, key: string): Json | undefined {
  return isObject(value) ? get(value, key) : undefined;
}

export function str(value: Json | undefined): string | undefined {
  return typeof value === "string" ? value : undefined;
}

const LONE_SURROGATE = /\p{Cs}/u;

function wellFormed(value: Json): boolean {
  if (typeof value === "string") return !LONE_SURROGATE.test(value);
  if (Array.isArray(value)) return value.every(wellFormed);
  if (isObject(value)) return Object.entries(value).every(([key, item]) => !LONE_SURROGATE.test(key) && wellFormed(item));
  return true;
}

/**
 * `input` as plain JSON data, the value the Rust crate would read from `JSON.stringify(input)`; `undefined` when it
 * has no JSON form (a cycle, a BigInt) or holds text Rust cannot read (a lone surrogate).
 */
export function toJson(input: unknown): Json | undefined {
  let value: Json;
  try {
    value = JSON.parse(JSON.stringify(input) ?? "null") as Json;
  } catch {
    return undefined;
  }
  return wellFormed(value) ? value : undefined;
}

/** A number as serde_json writes it (ryu's shortest form). `1.0` in the source text was read as `1`, so it writes `1`. */
function number(n: number): string {
  if (Object.is(n, -0)) return "-0.0";
  if (Number.isInteger(n) && n < 2 ** 64 && n >= -(2 ** 63)) return BigInt(n).toString();
  const [mantissa = "", exp = "0"] = n.toExponential().split("e");
  const sign = mantissa.startsWith("-") ? "-" : "";
  const digits = mantissa.replace(/^-/, "").replace(".", "");
  const point = Number(exp) + 1; // where the decimal point goes in `digits`
  const k = point - digits.length;
  let out: string;
  if (k >= 0 && point <= 16) out = `${digits}${"0".repeat(k)}.0`;
  else if (point > 0 && point <= 16) out = `${digits.slice(0, point)}.${digits.slice(point)}`;
  else if (point > -5 && point <= 0) out = `0.${"0".repeat(-point)}${digits}`;
  else out = `${digits[0]}${digits.length > 1 ? `.${digits.slice(1)}` : ""}e${point - 1}`;
  return sign + out;
}

/** `value` as serde_json's `Value::to_string` writes it: compact, keys in order. */
export function serdeText(value: Json): string {
  if (typeof value === "number") return number(value);
  if (Array.isArray(value)) return `[${value.map(serdeText).join(",")}]`;
  if (isObject(value)) {
    return `{${Object.entries(value).map(([key, item]) => `${JSON.stringify(key)}:${serdeText(item)}`).join(",")}}`;
  }
  return JSON.stringify(value);
}
