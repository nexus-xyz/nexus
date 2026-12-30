// How a theme may arrange the desktop workspace: which Workbench tool opens on start and how wide, the order of the
// Workbench's tools, and the order of the sidebar's places.
//
// A layout names items by stable ids (`TOOLS`, `PLACES`). A list orders them; an item it leaves out is hidden. Only an
// item another way still opens may be hidden (`HIDEABLE_TOOLS`, `HIDEABLE_PLACES`), so hiding never takes a feature
// away. Anything unknown, repeated or unsafe refuses the whole layout. The browser may open at a web page, `https` only,
// on a public host name and without credentials.
import { type Json, type JsonObject, get, isObject } from "./json";
import { Refusal } from "./refusal";
import { asciiLower, isAsciiDigits, isAsciiHex, isControl, isWhite } from "./text";

/** The Workbench's tools and the side chat, in Nexus's own order. */
export const TOOLS = ["changes", "files", "browser", "terminal", "artifacts", "agents", "side-chat"] as const;
/** The tools a layout may hide: each has a palette row that opens it. */
export const HIDEABLE_TOOLS = ["changes", "files", "browser", "terminal"] as const;
/** The tools a layout may open on start: every tool but the side chat, which needs a session. */
export const FOCUS_TOOLS = ["changes", "files", "browser", "terminal", "artifacts", "agents"] as const;
/** The sidebar's places, in Nexus's own order. */
export const PLACES = ["assistant", "new-session", "search", "inbox", "artifacts", "more"] as const;
/** The places a layout may hide: Artifacts, which the palette's Artifacts page opens. */
export const HIDEABLE_PLACES = ["artifacts"] as const;
/** The narrowest and widest share of the window the focused tool may take. */
export const WIDTH_MIN = 0.3;
export const WIDTH_MAX = 0.7;

/** The tool the theme opens on start. Each field is what the layout wrote, so `layoutJson` gives back the same JSON. */
export type Focus = { tool: string; width: number | null; openOnStart: boolean | null; url: string | null };

/** A theme's arrangement of the workspace. A part it leaves out keeps Nexus's own. */
export type Layout = { focus: Focus | null; tools: string[] | null; places: string[] | null };

/** Whether the focused tool opens on start: yes unless the layout says `"openOnStart": false`. */
export const opensOnStart = (focus: Focus): boolean => focus.openOnStart ?? true;

const has = (list: readonly string[], id: string) => list.includes(id);

/** An object with only `allowed` keys. */
function object(value: Json, allowed: readonly string[]): JsonObject | Refusal {
  if (!isObject(value)) return new Refusal("not_object");
  const extra = Object.keys(value).find((key) => !has(allowed, key));
  return extra === undefined ? value : new Refusal("unknown_field", extra);
}

/** A list of ids from `known`, each once, holding every id that may not be hidden; each element checked in turn. */
function order(value: Json, known: readonly string[], hideable: readonly string[]): string[] | Refusal {
  if (!Array.isArray(value)) return new Refusal("bad_list");
  const ids: string[] = [];
  for (const id of value) {
    if (typeof id !== "string") return new Refusal("bad_list");
    if (!has(known, id)) return new Refusal("unknown_id", id);
    if (ids.includes(id)) return new Refusal("duplicate_id", id);
    ids.push(id);
  }
  const essential = known.find((id) => !has(hideable, id) && !ids.includes(id));
  return essential === undefined ? ids : new Refusal("essential_hidden", essential);
}

/**
 * The last labels of names only a local network answers: `localhost`, mDNS `.local`, the private-use `.internal`, the
 * common `.lan`, and `.arpa` (the home network's `home.arpa` and the reverse-lookup names; no web page lives there).
 */
export const LOCAL_SUFFIXES = ["localhost", "local", "internal", "lan", "arpa"] as const;

const INTERNATIONAL =/^[\p{L}\p{M}\p{N}]$/u;

function labelOk(label: string): boolean {
  const punycode = /^xn--/i.test(label);
  if (label === "" || (punycode && label.length <= 4)) return false;
  for (const c of label) {
    const ascii = c.charCodeAt(0) < 0x80 && c.length === 1;
    if (ascii ? !/[A-Za-z0-9_-]/.test(c) : punycode || !INTERNATIONAL.test(c)) return false;
  }
  return true;
}

/**
 * The lower-case host of an `https` address with a host and no credentials, as the browser may open it. Only the
 * plain form is read: `https://`, a host name of two labels or more, an optional port, then nothing or a path, query or
 * fragment. A host name's labels hold letters, digits, `-` and `_`, or Unicode letters, marks and digits, with an ASCII
 * last label; anything a browser would rewrite first (backslashes, `@`, percent escapes) is refused. So is a host the
 * local network answers: an IP address, a one-label name, and a name under `LOCAL_SUFFIXES`.
 */
export function httpsDomain(address: string): string | null {
  let start = 0;
  let end = address.length;
  while (start < end && address.charCodeAt(start) <= 0x20) start++;
  while (end > start && address.charCodeAt(end - 1) <= 0x20) end--;
  const trimmed = address.slice(start, end);
  const split = trimmed.indexOf("://");
  if (split < 0 || asciiLower(trimmed.slice(0, split)) !== "https") return null;
  const rest = trimmed.slice(split + 3);
  const stop = rest.search(/[/?#]/);
  const authority = stop < 0 ? rest : rest.slice(0, stop);
  let host = authority;
  const colon = authority.lastIndexOf(":");
  if (colon >= 0) {
    const port = authority.slice(colon + 1);
    if (!isAsciiDigits(port) || (port !== "" && Number(port) > 65535)) return null;
    host = authority.slice(0, colon);
  }
  const name = host.endsWith(".") ? host.slice(0, -1) : host;
  const labels = name.split(".");
  if (!labels.every(labelOk)) return null;
  // A host ending in a number is an IPv4 address to a browser, in any of its forms: no IP address is read.
  const last = labels[labels.length - 1]!;
  const numeric = isAsciiDigits(last) || (/^0x/i.test(last) && isAsciiHex(last.slice(2)));
  // A name only the local network answers: one label (`intranet`), or a name under `LOCAL_SUFFIXES`. The last label is
  // ASCII (an international one in punycode), so no compatibility form (`ｌｏｃａｌ`, `１`) gets past these checks and
  // becomes one of these names, or a number, in the browser.
  const local = labels.length < 2 || !/^[\x00-\x7f]*$/.test(last) || has(LOCAL_SUFFIXES, asciiLower(last));
  if (numeric || local) return null;
  return host.toLowerCase();
}

/** A page the browser may open on start, kept as written: nothing a browser would strip or rewrite first in it. */
function pageOk(address: string): boolean {
  for (const c of address) if (isWhite(c) || isControl(c) || c === "\\") return false;
  return httpsDomain(address) !== null;
}

function focus(value: Json): Focus | Refusal {
  const fields = object(value, ["tool", "width", "openOnStart", "url"]);
  if (fields instanceof Refusal) return fields;
  const tool = get(fields, "tool");
  if (typeof tool !== "string" || !has(FOCUS_TOOLS, tool)) return new Refusal("bad_focus_tool", "tool");
  const width = get(fields, "width");
  if (width !== undefined && !(typeof width === "number" && width >= WIDTH_MIN && width <= WIDTH_MAX)) {
    return new Refusal("bad_width", "width");
  }
  const open = get(fields, "openOnStart");
  if (open !== undefined && typeof open !== "boolean") return new Refusal("bad_open_on_start", "openOnStart");
  const url = get(fields, "url");
  if (url !== undefined) {
    // Only the browser opens a page, and only an https one.
    if (tool !== "browser") return new Refusal("url_not_browser", "url");
    if (typeof url !== "string" || !pageOk(url)) return new Refusal("bad_url", "url");
  }
  return { tool, width: width ?? null, openOnStart: open ?? null, url: url ?? null };
}

function tabs(value: Json): string[] | Refusal {
  const pane = object(value, ["tabs"]);
  if (pane instanceof Refusal) return pane;
  const list = get(pane, "tabs");
  if (list === undefined) return new Refusal("bad_list", "tabs");
  const ids = order(list, TOOLS, HIDEABLE_TOOLS);
  return ids instanceof Refusal ? ids.under("tabs") : ids;
}

/** A part of the layout, read by `read` with its refusals placed under `name`; `null` when it is left out. */
function part<T>(fields: JsonObject, name: string, read: (value: Json) => T | Refusal): T | null | Refusal {
  const raw = get(fields, name);
  if (raw === undefined) return null;
  const got = read(raw);
  return got instanceof Refusal ? got.under(name) : got;
}

/** A layout from untrusted JSON (`{ focus?, sidePane?: { tabs }, sidebar? }`), or why not. */
export function parseLayout(value: Json): Layout | Refusal {
  const fields = object(value, ["focus", "sidePane", "sidebar"]);
  if (fields instanceof Refusal) return fields;
  const focused = part(fields, "focus", focus);
  if (focused instanceof Refusal) return focused;
  const tools = part(fields, "sidePane", tabs);
  if (tools instanceof Refusal) return tools;
  const places = part(fields, "sidebar", (raw) => order(raw, PLACES, HIDEABLE_PLACES));
  if (places instanceof Refusal) return places;
  // A focused tool the layout hides could not open.
  if (focused && tools && !tools.includes(focused.tool)) return new Refusal("focus_hidden", focused.tool);
  return { focus: focused, tools, places };
}

/** The layout as the server stores it: only the parts and fields it was given, in a fixed order. */
export function layoutJson(layout: Layout): JsonObject {
  const out: JsonObject = {};
  if (layout.focus) {
    const { tool, width, openOnStart, url } = layout.focus;
    const part: JsonObject = { tool };
    if (width !== null) part.width = width;
    if (openOnStart !== null) part.openOnStart = openOnStart;
    if (url !== null) part.url = url;
    out.focus = part;
  }
  if (layout.tools) out.sidePane = { tabs: [...layout.tools] };
  if (layout.places) out.sidebar = [...layout.places];
  return out;
}
