import type { createArtifactsClient } from "@nexus/kit";

type Artifacts = Pick<ReturnType<typeof createArtifactsClient>, "registerNotificationDevice" | "revokeNotificationDevice">;

/**
 * This phone as Gateway's push device (`POST /v1/notifications/devices`), for the sign-in that registered it. Sign-out
 * revokes it (`signed_out`) before the sign-in's token goes, so the next person here gets no one else's push. No React
 * Native, so vitest runs it.
 */
let held: { artifacts: Artifacts; id: string } | undefined;

/** Registers this phone's push token with the sign-in's Gateway, or refreshes it: the same token is the same device. */
export async function registerPushDevice(artifacts: Artifacts, platform: "ios" | "android", token: string): Promise<string> {
  const device = await artifacts.registerNotificationDevice(platform, token);
  held = { artifacts, id: device.id };
  return device.id;
}

/** Sign-out: stop push to this phone. A Gateway that does not answer leaves the device to expire there. */
export async function revokePushDevice(): Promise<void> {
  const device = held;
  held = undefined;
  if (device) await device.artifacts.revokeNotificationDevice(device.id, "signed_out").catch(() => undefined);
}
