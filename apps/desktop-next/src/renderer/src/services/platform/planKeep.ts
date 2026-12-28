import { PlanToken } from '@shared/planToken'
import { inStore, type PlanRow } from './planStore'

export { dropPlan } from './planStore'

// On the website the person's Claude sign-in stays in this browser (the desktop app: src/host/plans/keychain.ts). It is in
// IndexedDB, encrypted with a key that the browser holds and gives to no script, one for each person. It goes with a
// disconnect and with the sign-out (../forgetPerson.ts). What that does not cover: a script that runs in this page could
// ask the browser to decrypt it, as this file does. It is never in the page's state, a log or a readable request.

/** One person's row opens as theirs only. */
const boundTo = (iv: Uint8Array<ArrayBuffer>, person: string) => ({ name: 'AES-GCM', iv, additionalData: new TextEncoder().encode(person) })

export async function keepPlan(person: string, token: PlanToken): Promise<void> {
  try {
    const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
    const iv = crypto.getRandomValues(new Uint8Array(12))
    const sealed = await crypto.subtle.encrypt(boundTo(iv, person), key, new TextEncoder().encode(token.reveal()))
    await inStore('readwrite', (store) => store.put({ key, iv, sealed } satisfies PlanRow, person))
  } catch {
    // Its own words could hold anything.
    throw new Error("This browser can't store your Claude sign-in. If this is a private window, use a normal one.")
  }
}
export async function keptPlan(person: string): Promise<PlanToken | undefined> {
  try {
    const row = await inStore<PlanRow | undefined>('readonly', (store) => store.get(person))
    return row && PlanToken.of(new TextDecoder().decode(await crypto.subtle.decrypt(boundTo(row.iv, person), row.key, row.sealed)))
  } catch {
    return undefined
  }
}
/** Whether there is one. It is not opened for that. */
export const hasPlan = (person: string): Promise<boolean> => inStore('readonly', (store) => store.count(person)).then((count) => count > 0, () => false)
