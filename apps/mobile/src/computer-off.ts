/**
 * Computers that refused a request because Remote control is off or not allowed there, by the presence generation the
 * refusal came at. The composer, Run on and Computers then show the computer off, whatever an older presence says,
 * until the computer publishes a new presence (a new generation: the switch changed). No React Native, so vitest runs it.
 */
import type { ComputerPresence } from "@nexus/kit/computer-types";
import type { OffReason } from "./computer-status";

const refused = new Map<string, { generation: number; reason: OffReason }>();

/** The computer refused a request for `reason` while its presence was at `generation`. */
export function noteOff(computer: Pick<ComputerPresence, "computerId" | "generation">, reason: OffReason) {
  refused.set(computer.computerId, { generation: computer.generation, reason });
}

/** The computer answered a request: whatever it refused before no longer holds. */
export function clearOff(computerId: string) {
  refused.delete(computerId);
}

/** Why the computer takes no request, from a refusal at its presence's generation; none after a new presence. */
export function heldOff(computer: Pick<ComputerPresence, "computerId" | "generation">): OffReason | undefined {
  const held = refused.get(computer.computerId);
  return held && held.generation === computer.generation ? held.reason : undefined;
}

/** The presence as the screens read it: Remote control off while a refusal at its generation holds. */
export function shownPresence<T extends Pick<ComputerPresence, "computerId" | "generation" | "enabled">>(computer: T): T {
  return computer.enabled && heldOff(computer) ? { ...computer, enabled: false } : computer;
}
