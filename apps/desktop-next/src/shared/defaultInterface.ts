// A window with the default interface: for as long as it is open it wears no color theme, layout or background of the
// person's, and deletes none of them. Main opens one for `--default-interface` and from the dialog after crashes; the
// page knows it by its address (`?interface=default`), so it knows before it draws.

/** What to start the app with. No system tells an app reliably which keys were held as it started. */
export const DEFAULT_INTERFACE_ARG = '--default-interface'

/** The search of a page address with nothing else in it. */
export const DEFAULT_INTERFACE_SEARCH = '?interface=default'

export const isDefaultInterface =(search: string) => new URLSearchParams(search).get('interface') === 'default'

/** `address` with the default interface, or without it. */
export function withDefaultInterface(address: string, on = true): string {
  const url = new URL(address)
  if (on) url.searchParams.set('interface', 'default')
  else url.searchParams.delete('interface')
  return url.href
}
