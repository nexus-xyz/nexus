import { expect, test } from "vitest";
import { devicePresenceMessage, isOnline, ONLINE_MS, signDevicePresence } from "./device-presence";
import { fromB64u, importDeviceSecret, verify } from "./e2e";

const scope = { gateway: "https://gateway.test", tenantId: "ten_1", personId: "usr_ü" };

test("the heartbeat frames each part by its UTF-8 length, as Gateway checks it", () => {
  // The same bytes as Gateway's `handlers::device_presence` test.
  expect(devicePresenceMessage({ version: 1, scope, deviceId: "dev_phone", issuedAt: 1_700_000_000_000 }))
    .toBe("nexus-device-presence-v1\n20:https://gateway.test5:ten_16:usr_ü9:dev_phone13:1700000000000");
});

test("a heartbeat is signed by the device's own key", async () => {
  const holder = await importDeviceSecret(new Uint8Array(64).fill(7));
  const beat = await signDevicePresence(holder, scope, "dev_phone", 1_700_000_000_000);
  expect(beat).toMatchObject({ version: 1, scope, deviceId: "dev_phone", issuedAt: 1_700_000_000_000 });
  expect(await verify(holder.signingKey, devicePresenceMessage(beat), fromB64u(beat.signature)!)).toBe(true);
  expect(await verify(holder.signingKey, devicePresenceMessage({ ...beat, deviceId: "dev_other" }), fromB64u(beat.signature)!)).toBe(false);
});

test("a device seen within the last minute, by Gateway's clock, is online", () => {
  expect(isOnline(1_000, 1_000)).toBe(true);
  expect(isOnline(1_000, 1_000 + ONLINE_MS - 1)).toBe(true);
  expect(isOnline(1_000, 1_000 + ONLINE_MS)).toBe(false);
});
