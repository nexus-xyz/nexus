import { newIdempotencyKey, type CloudMachine, type CoreClient } from "@nexus/kit";
import { forwardedUrl, type Preview } from "./session-output";

type Core = Pick<CoreClient, "cloudMachine" | "wakeCloudMachine" | "cloudMachineLink">;

/** How long Open preview waits for a sleeping machine to wake: 20 looks, 3 seconds apart, as steering waits. */
const WAKE_LOOKS = 20;
const WAKE_EVERY_MS = 3_000;

/** Why a preview did not open, in words the card shows as they are. */
export class PreviewProblem extends Error {}

const gone = (machine: CloudMachine) => machine.state === "failed" || machine.state === "gone";

/**
 * A link the phone can open for a cloud session's preview: the port forwarded from its machine, with the page the agent
 * opened. A sleeping machine wakes for it first (DESIGN.md, Summary: "A sleeping computer wakes for it"), while the card
 * says "Starting the preview…". The dev server itself may not have outlived the sleep; the page then says so.
 */
export async function cloudPreviewLink(core: Core, machineId: string, preview: Preview, wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms))): Promise<string> {
  let machine = await core.cloudMachine(machineId);
  if (gone(machine)) throw new PreviewProblem("This session's machine is gone.");
  if (machine.state === "sleeping" || machine.state === "stopping") await core.wakeCloudMachine(machineId, newIdempotencyKey());
  for (let look = 0; machine.state !== "ready"; look++) {
    if (look >= WAKE_LOOKS) throw new PreviewProblem("The machine didn't wake in time. Try again.");
    await wait(WAKE_EVERY_MS);
    machine = await core.cloudMachine(machineId);
    if (gone(machine)) throw new PreviewProblem("This session's machine is gone.");
  }
  const link = await core.cloudMachineLink(machineId, { kind: "port", port: preview.port }, newIdempotencyKey());
  return forwardedUrl(link.url, preview);
}
