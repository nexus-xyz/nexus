interface Reader {
  active(): boolean
  enabled(): boolean
  print(): void
}

const readers = new Map<HTMLElement, Reader>()

export function offerPrint(root: HTMLElement, reader: Reader) {
  readers.set(root, reader)
  return () => { if (readers.get(root) === reader) readers.delete(root) }
}

export function printTarget(): Reader | undefined {
  // The palette restores focus before running a command. Its target can change while it is open.
  const visible = [...readers].filter(([root]) =>
    root.isConnected && !root.closest('[inert], [hidden]') && root.checkVisibility({ visibilityProperty: true }))
  const target = visible.find(([root]) => root.contains(document.activeElement))
    ?? visible.find(([, reader]) => reader.active())
    ?? (visible.length === 1 ? visible[0] : undefined)
  return target?.[1].enabled() ? target[1] : undefined
}
