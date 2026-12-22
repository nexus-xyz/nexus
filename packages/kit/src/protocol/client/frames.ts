// Reads what the server sends. The types come from protocol.json, but a server's text is only checked here for the
// fields the client itself uses.
import type { ErrorObject, ServerHello } from "../types";

export type Fields = { [key: string]: unknown };

export const isObject = (value: unknown): value is Fields =>
  typeof value === "object" && value !== null && !Array.isArray(value);

export type Frame =
  | { kind: "hello"; hello: ServerHello }
  | { kind: "ok"; id: number; ok: Fields }
  | { kind: "error"; id?: number; error: ErrorObject }
  /** An answer whose content is not one. Its call must not wait for another. */
  | { kind: "unreadable"; id: number }
  | { kind: "push"; event: string; sub?: number; payload: unknown }
  /** A shape from a later version. Skip it. */
  | { kind: "unknown" };

export function readError(value: unknown): ErrorObject | undefined {
  if (!isObject(value) || typeof value.code !== "string" || typeof value.type !== "string") return undefined;
  return { ...value, type: value.type, code: value.code, message: typeof value.message === "string" ? value.message : "" };
}

/** The frame in `text`, or `undefined` for text that is not the protocol: the connection is broken. */
export function readFrame(text: string): Frame | undefined {
  let frame: unknown;
  try {
    frame = JSON.parse(text);
  } catch {
    return undefined;
  }
  if (!isObject(frame)) return undefined;
  if (isObject(frame.hello)) return { kind: "hello", hello: frame.hello as unknown as ServerHello };
  const id = typeof frame.id === "number" ? frame.id : undefined;
  if (id !== undefined && isObject(frame.ok)) return { kind: "ok", id, ok: frame.ok };
  const error = readError(frame.error);
  if (error) return { kind: "error", id, error };
  if (id !== undefined && ("ok" in frame || "error" in frame)) return { kind: "unreadable", id };
  if (typeof frame.event === "string") {
    return { kind: "push", event: frame.event, sub: typeof frame.sub === "number" ? frame.sub : undefined, payload: frame.payload };
  }
  return { kind: "unknown" };
}
