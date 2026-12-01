import type { CloudMachine, CloudMachineState } from "@nexus/kit";
import { describe, expect, it, vi } from "vitest";
import { cloudPreviewLink, PreviewProblem } from "./session-preview";

const machine = (state: CloudMachineState): CloudMachine => ({
  id: "cm_1", sessionId: "t_1", title: null, name: "Cloud", provider: "boat", size: "default", state, error: null,
  createdAt: "2026-11-30T00:00:00Z", sleepingSince: null, stopReason: null, queuedUntil: null, hostOnline: state === "ready",
});
const preview = { url: "http://localhost:5173/settings", port: 5173, label: "localhost:5173/settings" };

function core(states: CloudMachineState[]) {
  let look = 0;
  return {
    cloudMachine: vi.fn(async () => machine(states[Math.min(look++, states.length - 1)]!)),
    wakeCloudMachine: vi.fn(async () => machine("starting")),
    cloudMachineLink: vi.fn(async () => ({ url: "https://p-5173.cm1.nexus.run", expiresAt: null })),
  };
}

describe("opening a cloud session's preview", () => {
  it("asks an awake machine for its port's link, and opens the page the agent opened", async () => {
    const client = core(["ready"]);
    expect(await cloudPreviewLink(client, "cm_1", preview, async () => undefined)).toBe("https://p-5173.cm1.nexus.run/settings");
    expect(client.wakeCloudMachine).not.toHaveBeenCalled();
    expect(client.cloudMachineLink).toHaveBeenCalledWith("cm_1", { kind: "port", port: 5173 }, expect.any(String));
  });

  it("wakes a sleeping machine first, and waits for it", async () => {
    const client = core(["sleeping", "starting", "ready"]);
    const waits: number[] = [];
    expect(await cloudPreviewLink(client, "cm_1", preview, async (ms) => { waits.push(ms); })).toBe("https://p-5173.cm1.nexus.run/settings");
    expect(client.wakeCloudMachine).toHaveBeenCalledTimes(1);
    expect(waits).toEqual([3_000, 3_000]);
  });

  it("says when the machine is gone, or does not wake in time", async () => {
    await expect(cloudPreviewLink(core(["gone"]), "cm_1", preview, async () => undefined)).rejects.toEqual(new PreviewProblem("This session's machine is gone."));
    await expect(cloudPreviewLink(core(["sleeping", "failed"]), "cm_1", preview, async () => undefined)).rejects.toBeInstanceOf(PreviewProblem);
    const slow = core(["sleeping", "starting"]);
    await expect(cloudPreviewLink(slow, "cm_1", preview, async () => undefined)).rejects.toEqual(new PreviewProblem("The machine didn't wake in time. Try again."));
    expect(slow.cloudMachineLink).not.toHaveBeenCalled();
  });
});
