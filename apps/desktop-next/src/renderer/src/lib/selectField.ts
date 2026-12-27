/** Ctrl+F while a find field is open: the old word is selected, so that typing takes its place. */
export function selectField(label: string) {
  const field = document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)
  field?.focus()
  field?.select()
}
