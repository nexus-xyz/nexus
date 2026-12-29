import { sendingOf, useMachine } from '@/features/cloud-machines'

/**
 * The words of an answer or a message on its way: no time limit ends it, as a cloud machine that sleeps wakes for it
 * first. Apart from the card that asks (components/Card.tsx), which a session loads only when it has something to ask.
 */
export const useSending = (session: string) => sendingOf(useMachine(session))
