/** The network can change at the very moment that a part loads (another Wi-Fi, a VPN): the next try has it. In ms. */
const AGAIN = [300, 1_500]
/** Loads a part, and asks twice more for one that does not come. */
export async function loadAgain<T>(load: () => Promise<T>): Promise<T> {
  for (const wait of AGAIN) {
    try {
      return await load()
    } catch {
      await new Promise((resolve) => setTimeout(resolve, wait))
    }
  }
  return load()
}

/** Loads a part that nobody waits for. A page that is offline by then loads it when it is back. */
export function whenLoaded<T>(load: () => Promise<T>, start: (part: T) => void): void {
  void loadAgain(load).then(start, () => window.addEventListener('online', () => whenLoaded(load, start), { once: true }))
}
