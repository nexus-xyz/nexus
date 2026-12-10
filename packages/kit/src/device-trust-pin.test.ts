import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { DeviceTrustMode } from "./device-trust";
import { deviceTrustOwner, memoryDeviceTrustPins, offeredDeviceTrust, settleDeviceTrust, storageDeviceTrustPins, trustGatewayList } from "./device-trust-pin";

type Step = { offered: DeviceTrustMode; followed: DeviceTrustMode; owner?: string } | { opt_in: true; owner?: string };
const vectors = JSON.parse(readFileSync(fileURLToPath(new URL("../../../crates/nexus-workbench/tests/fixtures/device-trust-pin.json", import.meta.url)), "utf8")) as {
  cases: { name: string; memory: "none" | "verified" | "anchor"; steps: Step[] }[];
};

const GATEWAY = "https://gw.test";

describe("device trust pin", () => {
  // The kit keeps no approval memory in the pin: the rule never reads it, so every case runs as it is.
  for (const vector of vectors.cases) {
    it(`shared vector: ${vector.name}`, () => {
      const pins = memoryDeviceTrustPins();
      for (const step of vector.steps) {
        const owner = deviceTrustOwner(GATEWAY, step.owner ?? "user_ada");
        if ("opt_in" in step) trustGatewayList(owner, pins);
        else expect(settleDeviceTrust(owner, { devices: [], trust: step.offered }, pins).mode).toBe(step.followed);
      }
    });
  }

  it("says when Gateway's list waits for the opt-in", () => {
    const pins = memoryDeviceTrustPins();
    const owner = deviceTrustOwner(GATEWAY, "user_ada");
    expect(settleDeviceTrust(owner, { trust: "gateway" }, pins)).toEqual({ mode: "approvals", gatewayWaits: true });
    expect(settleDeviceTrust(owner, { trust: "approvals" }, pins)).toEqual({ mode: "approvals", gatewayWaits: false });
    trustGatewayList(owner, pins);
    expect(settleDeviceTrust(owner, { trust: "gateway" }, pins)).toEqual({ mode: "gateway", gatewayWaits: false });
  });

  it("reads the offered mode from the list: absent or unknown is approvals", () => {
    expect(offeredDeviceTrust({ trust: "gateway" })).toBe("gateway");
    expect(offeredDeviceTrust({ trust: "approvals" })).toBe("approvals");
    expect(offeredDeviceTrust({})).toBe("approvals");
    expect(offeredDeviceTrust({ trust: "other" })).toBe("approvals");
    expect(offeredDeviceTrust(undefined)).toBe("approvals");
  });

  it("names one owner per person on a Gateway, with or without a trailing slash", () => {
    expect(deviceTrustOwner("https://gw.test/", "user_ada")).toBe(deviceTrustOwner(GATEWAY, "user_ada"));
    expect(deviceTrustOwner(GATEWAY, "user_ada")).not.toBe(deviceTrustOwner(GATEWAY, "user_bob"));
    expect(deviceTrustOwner(GATEWAY, "user_ada")).not.toBe(deviceTrustOwner("https://other.test", "user_ada"));
  });

  it("keeps pins in a storage, and reads an unknown value as no pin", () => {
    const held = new Map<string, string>();
    const pins = storageDeviceTrustPins({ getItem: (key) => held.get(key) ?? null, setItem: (key, value) => void held.set(key, value) });
    const owner = deviceTrustOwner(GATEWAY, "user_ada");
    trustGatewayList(owner, pins);
    expect(settleDeviceTrust(owner, { trust: "gateway" }, pins).mode).toBe("gateway");
    for (const key of held.keys()) held.set(key, "something else");
    expect(settleDeviceTrust(owner, { trust: "gateway" }, pins).mode).toBe("approvals");
  });
});
