import { useSyncExternalStore } from "react";
import { hideAuthor, parseHidden, unhideAuthor, type HiddenAuthor } from "@/hidden-authors";
import { Storage } from "@/store";

/**
 * The hidden authors on this device (`hidden:authors` in `store.ts`), the same in every screen at once. Sign-out
 * clears it with the rest (`forgetAll`), so it is read again from storage, not kept only in memory.
 */
const KEY = "hidden:authors";
const listeners = new Set<() => void>();
let raw: string | null | undefined;
let list: HiddenAuthor[] = [];

function current(): HiddenAuthor[] {
  let now: string | null;
  try {
    now = Storage.getItemSync(KEY);
  } catch {
    return list;
  }
  if (now !== raw) {
    raw = now;
    list = parseHidden(now);
  }
  return list;
}

function write(next: HiddenAuthor[]) {
  const value = JSON.stringify(next);
  try {
    Storage.setItemSync(KEY, value);
  } catch {
    void Storage.setItemAsync(KEY, value).catch(() => undefined);
  }
  raw = value;
  list = next;
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

export function useHiddenAuthors() {
  const hidden = useSyncExternalStore(subscribe, current);
  return {
    hidden,
    hide: (entry: HiddenAuthor) => write(hideAuthor(current(), entry)),
    unhide: (key: string) => write(unhideAuthor(current(), key)),
  };
}
