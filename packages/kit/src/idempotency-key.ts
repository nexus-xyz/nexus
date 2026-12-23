// In a file of its own, so the core protocol's client needs no package: Node runs it from source with nothing installed.

/** A fresh idempotency key: a UUID where the runtime has `crypto.randomUUID`, else time and randomness (React Native). */
export function newIdempotencyKey(): string {
  const random = globalThis.crypto?.randomUUID?.();
  return random ?? `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}-${Math.random().toString(36).slice(2)}`;
}
