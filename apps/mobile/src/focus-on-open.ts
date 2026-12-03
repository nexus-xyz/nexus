import { useEffect, useRef, type RefObject } from "react";
import { AccessibilityInfo, AppState } from "react-native";
import { useDrawerStatus } from "expo-router/drawer";

/** How long after the screen shows the field takes focus: the glow is rising, and the keyboard follows it. */
export const FOCUS_AFTER = 350;

/**
 * A new chat opens ready to type: its message field takes focus and the keyboard comes up, once when the screen
 * opens and again each time the app comes back from the background to it. `ready` is false while the field should
 * keep still: another screen is in front, a sheet or menu is open, or the chat has begun. It does nothing while
 * VoiceOver or TalkBack runs (they move focus themselves), while the sidebar is open, or while the app is not in front.
 */
export function useFocusOnOpen(input: RefObject<{ focus(): void } | null>, ready: boolean) {
  const sidebarOpen = useDrawerStatus() === "open";
  const now = useRef({ ready, sidebarOpen });
  now.current = { ready, sidebarOpen };
  const opened = useRef(false);

  useEffect(() => {
    if (!ready || opened.current) return;
    const timer = setTimeout(() => {
      opened.current = true;
      void focusIfStill(input, now);
    }, FOCUS_AFTER);
    return () => clearTimeout(timer);
  }, [ready, input]);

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

async function focusIfStill(input: RefObject<{ focus(): void } | null>, now: RefObject<{ ready: boolean; sidebarOpen: boolean }>) {
  const reader = await AccessibilityInfo.isScreenReaderEnabled().catch(() => true);
  if (reader || !now.current.ready || now.current.sidebarOpen || AppState.currentState !== "active") return;
  input.current?.focus();
}
