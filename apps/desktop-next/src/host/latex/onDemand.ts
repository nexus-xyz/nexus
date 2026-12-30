/** Share one start across views. A failed load must not disable later attempts. */
export function onDemand<T>(load: () => Promise<T>) {
  let service: Promise<T> | undefined
  return () => service ??= load().catch(error => {
    service = undefined
    throw error
  })
}
