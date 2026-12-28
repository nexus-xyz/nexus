/** The message box on screen. A kept view (app/Views.tsx) has one too, and is inert. */
export const messageBox = () => document.querySelector<HTMLTextAreaElement>('textarea[data-composer]:not([inert] *)')

// A view that opens with its own message box asks for the cursor, though another box has it.

let wanted: string | undefined

export const wantCursor = (draft: string) => void (wanted = draft)

/** Once: true for the box of `draft` when it was asked for. */
export function cursorWanted(draft: string): boolean {
  if (wanted !== draft) return false
  wanted = undefined
  return true
}
