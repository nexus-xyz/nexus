/** Caret, handles, and selection for a themed text field. */
export function fieldColors(
  written: string | undefined,
  theme: { foreground: string; selection: string },
  platform: string,
): { selectionColor: string; cursorColor: string; selectionHandleColor: string } {
  const ink = written ?? theme.foreground;
  // Android assigns selectionColor to highlightColor as given. An opaque bar hides the glyphs, so the highlight stays
  // the theme's 20% ink. iOS uses selectionColor as the caret, so that stays the same ink as the cursor.
  const selectionColor = platform === "android" ? theme.selection : ink;
  return { selectionColor, cursorColor: ink, selectionHandleColor: ink };
}
