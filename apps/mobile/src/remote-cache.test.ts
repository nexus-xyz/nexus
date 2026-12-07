import { describe, expect, it, vi } from "vitest";
import { forgetDevices, keepComputers, onTrustChange, verifiedComputer } from "./remote-cache";

describe("a trust change", () => {
  it("forgets the computers verified with the old devices list, and tells the device links", () => {
    const core = {};
    keepComputers(core, [{ computerId: "c1" } as never], Date.now());
    expect(verifiedComputer(core, "c1")).toBeDefined();
    const heard = vi.fn();
    const stop = onTrustChange(core, heard);
    forgetDevices(core);
    expect(verifiedComputer(core, "c1")).toBeUndefined();
    expect(heard).toHaveBeenCalledTimes(1);
    stop();
    forgetDevices(core);
    expect(heard).toHaveBeenCalledTimes(1);
  });
});
