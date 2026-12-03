import * as SplashScreen from "expo-splash-screen";

/** Whether the app has shown its first screen this launch, and who waits for it. */
let revealed = false;
const waiting = new Set<() => void>();

/** Hides the splash screen and tells whoever waits (`whenRevealed`) that the first screen shows. */
export function revealApp() {
  SplashScreen.hide();
  if (revealed) return;
  revealed = true;
  for (const then of waiting) then();
  waiting.clear();
}

/**
 * Runs `then` once the first screen shows: now if it already does, else when the splash screen goes. Returns a function
 * that stops waiting, for a screen that goes first.
 */
export function whenRevealed(then: () => void): () => void {
  if (revealed) {
    then();
    return () => undefined;
  }
  waiting.add(then);
  return () => waiting.delete(then);
}
