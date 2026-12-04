import { CoreError } from "@nexus/kit";
import { devicePresenceMessage, HEARTBEAT_MS } from "@nexus/kit/device-presence";
import { fromB64u, importDeviceSecret, verify } from "@nexus/kit/e2e";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

vi.mock("react-native", () => ({ AppState: { currentState: "active", addEventListener: () => ({ remove() {} }) } }));
vi.mock("./auth", () => ({ useAuth: () => ({ core: null, gateway: undefined }) }));
vi.mock("./computers", () => ({ computerAccount: vi.fn() }));
vi.mock("./reconnect", () => ({ connectionSignal: () => undefined }));

const { heartbeatLoop, phoneHeartbeat } = await import("./phone-presence");

const scope = { gateway: "https://gateway.test", tenantId: "ten_1", personId: "usr_1" };

async function phone() {
  const holder = await importDeviceSecret(new Uint8Array(64).fill(3));
  return { scope, sender: { deviceId: "dev_phone", holder } };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

test("a heartbeat is signed by this phone's key for its own device, at the phone's time", async () => {
  const account = await phone();
  const publish = vi.fn(async () => ({}));
  const beat = phoneHeartbeat({ account: async () => account, publish, now: () => 1_700_000_000_000 });
  expect(await beat()).toBe(true);
  const [deviceId, body] = publish.mock.calls[0] as unknown as [string, { signature: string; issuedAt: number; deviceId: string }];
  expect(deviceId).toBe("dev_phone");
  expect(body).toMatchObject({ version: 1, scope, deviceId: "dev_phone", issuedAt: 1_700_000_000_000 });
  expect(await verify(account.sender.holder.signingKey, devicePresenceMessage(body as never), fromB64u(body.signature)!)).toBe(true);
});

test("the account is read once while heartbeats go through, and again after a failure", async () => {
  const account = vi.fn(phone);
  const publish = vi.fn(async () => ({}));
  const beat = phoneHeartbeat({ account, publish });
  await beat();
  await beat();
  expect(account).toHaveBeenCalledTimes(1);
  publish.mockRejectedValueOnce(new CoreError(503, "Service unavailable"));
  expect(await beat()).toBe(true);
  await beat();
  expect(account).toHaveBeenCalledTimes(2);
  // A phone not paired yet: it keeps trying, so it shows once approved.
  account.mockRejectedValueOnce(new Error("This phone needs approval from a trusted computer."));
  expect(await beat()).toBe(true);
});

test("an older Gateway without the route ends the heartbeats; a phone it does not know does not", async () => {
  const publish = vi.fn(async () => ({}));
  const beat = phoneHeartbeat({ account: phone, publish });
  publish.mockRejectedValueOnce(new CoreError(404, "no device", "device_not_found"));
  expect(await beat()).toBe(true);
  publish.mockRejectedValueOnce(new CoreError(404, "Not found"));
  expect(await beat()).toBe(false);
  expect(await beat()).toBe(false);
  expect(publish).toHaveBeenCalledTimes(2);
});

test("the loop beats at once, then every interval, and nothing after it stops", async () => {
  const beat = vi.fn(async () => true);
  const loop = heartbeatLoop(beat);
  loop.start();
  loop.start();
  await vi.advanceTimersByTimeAsync(0);
  expect(beat).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(HEARTBEAT_MS);
  expect(beat).toHaveBeenCalledTimes(2);
  loop.stop();
  await vi.advanceTimersByTimeAsync(HEARTBEAT_MS * 3);
  expect(beat).toHaveBeenCalledTimes(2);
  // Back in the foreground: one at once.
  loop.start();
  await vi.advanceTimersByTimeAsync(0);
  expect(beat).toHaveBeenCalledTimes(3);
  loop.stop();
});

test("a heartbeat that says stop ends the loop", async () => {
  const beat = vi.fn(async () => false);
  const loop = heartbeatLoop(beat);
  loop.start();
  await vi.advanceTimersByTimeAsync(HEARTBEAT_MS * 3);
  expect(beat).toHaveBeenCalledTimes(1);
});

test("a stop while a heartbeat is out schedules no next one", async () => {
  let finish: (keep: boolean) => void = () => {};
  const beat = vi.fn(() => new Promise<boolean>((resolve) => (finish = resolve)));
  const loop = heartbeatLoop(beat);
  loop.start();
  loop.stop();
  finish(true);
  await vi.advanceTimersByTimeAsync(HEARTBEAT_MS * 2);
  expect(beat).toHaveBeenCalledTimes(1);
});
