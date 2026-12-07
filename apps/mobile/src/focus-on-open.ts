import { useEffect, useRef, type RefObject } from "react";
import { AccessibilityInfo, AppState } from "react-native";
import { useDrawerStatus } from "expo-router/drawer";

/** How long after the screen shows the field takes focus, so the keyboard does not come up with its first frame. */
export const FOCUS_AFTER = 350;

/**
 * A new chat opens ready to type: its message field takes focus and the keyboard comes up, `after` ms once the screen
 * opens (the app's opening waits for its end), and again each time the app comes back from the background to it.
 * `ready` is false while the field should keep still: another screen is in front, a sheet or menu is open, or the chat
 * has begun. It does nothing while VoiceOver or TalkBack runs (they move focus themselves), while the sidebar is open,
 * or while the app is not in front.
 */
export function useFocusOnOpen(input: RefObject<{ focus(): void } | null>, ready: boolean, after = FOCUS_AFTER) {
  const sidebarOpen = useDrawerStatus() === "open";
  const now = useRef({ ready, sidebarOpen, mounted: true });
  now.current = { ready, sidebarOpen, mounted: true };
  const opened = useRef(false);
  // Gone once the screen goes: the screen reader's answer can come after, and a field torn down must not be focused.
  useEffect(() => () => {
    now.current.mounted = false;
  }, []);

  useEffect(() => {
    if (!ready || opened.current) return;
    const timer = setTimeout(() => {
      opened.current = true;
      void focusIfStill(input, now);
    }, after);
    return () => clearTimeout(timer);
  }, [ready, input, after]);

  useEffect(() => {
    let last: string | null | undefined = AppState.currentState;
    let timer: ReturnType<typeof setTimeout> | undefined;
    // Only back from the background: Control Center or a system alert only makes the app inactive for a moment.
    const change = AppState.addEventListener("change", (next) => {
      const back = last === "background" && next === "active";
      last = next;
      if (!back) return;
      clearTimeout(timer);
      timer = setTimeout(() => void focusIfStill(input, now), FOCUS_AFTER);
    });
    return () => {
      clearTimeout(timer);
      change.remove();
    };
  }, [input]);
}

async function focusIfStill(
  input: RefObject<{ focus(): void } | null>,
  now: RefObject<{ ready: boolean; sidebarOpen: boolean; mounted: boolean }>,
) {
  const reader = await AccessibilityInfo.isScreenReaderEnabled().catch(() => true);
  const still = now.current.mounted && now.current.ready && !now.current.sidebarOpen;
  if (reader || !still || AppState.currentState !== "active") return;
  input.current?.focus();
}
