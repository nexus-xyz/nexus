import { deliveryPending, type Delivery } from "./code-control";

/** The delivery is a message that was sent to wait for a sleeping computer. */
function waited(delivery: Delivery): boolean {
  return "waitsFor" in delivery && !!delivery.waitsFor;
}

/**
 * A waiting message's own receipt shows in place of the computer's state while the computer sleeps: while it waits,
 * and after it was cancelled, rejected or expired. A completed one does not: the computer's state shows again.
 */
export function showsOwnReceipt(delivery: Delivery): boolean {
  return waited(delivery) && delivery.kind !== "completed";
}

/**
 * "Send when … is back" shows while the computer sleeps. One waiting message at a time: while one is pending, its
 * receipt and Cancel show instead. Once it ends, the next message may wait.
 */
export function canSendLater({ ready, asleep, stopping, delivery }: { ready: boolean; asleep: string | undefined; stopping: boolean; delivery: Delivery }): boolean {
  return !ready && !!asleep && !stopping && !(waited(delivery) && deliveryPending(delivery));
}
