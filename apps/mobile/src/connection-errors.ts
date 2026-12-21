import { CoreError } from "@nexus/kit";

/** A failure that a later attempt may not repeat: no answer, a timeout, a 5xx, 408 or 429. */
export function transientError(error: unknown): boolean {
  if (error instanceof CoreError) return error.status >= 500 || error.status === 408 || error.status === 429;
  // fetch rejects with a TypeError when the network fails; a read deadline aborts with TimeoutError.
  if (error instanceof TypeError) return true;
  // A DOMException is not always an Error subclass, so read its name directly.
  const name = typeof error === "object" && error !== null && "name" in error ? error.name : undefined;
  return name === "TimeoutError" || name === "AbortError";
}
