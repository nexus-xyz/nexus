import { part } from '@/models/registry'
import { useAsked } from './asked'

const Waits = part(() => import('./Listen').then((m) => m.Waits))

/** Listens for Nexus's answers to comments, also while the Artifacts tab is closed, and only when one is due. */
export function DueAnswers({ session }: { session: string }) {
  const due = useAsked((all) => Object.values(all).some((one) => one?.session === session && !one.done))
  return due ? <Waits session={session} /> : null
}
