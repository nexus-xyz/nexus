import type { createArtifactsClient } from "@nexus/kit";

type Artifacts = Pick<ReturnType<typeof createArtifactsClient>, "registerNotificationDevice" | "revokeNotificationDevice">;

/**
 * This phone as Gateway's push device (`POST /v1/notifications/devices`), for each sign-in that registered it. Gateway
 * keeps a device for each organization: a switch makes a new one in the new organization. So a switch revokes the old
 * organization's device, and sign-out revokes the last one (`signed_out`), each before its sign-in's token goes. The
 * phone then takes push only for the organization it is in, and the next person here gets no one else's push. No
 * React Native, so vitest runs it.
 */
const held = new Map<Artifacts, string>();
/** The sign-ins given up: a registration still in flight on one is revoked as it lands, while its token still works. */
const retired = new WeakSet<Artifacts>();

/** Registers this phone's push token with the sign-in's Gateway, or refreshes it: the same token is the same device. */
export async function registerPushDevice(artifacts: Artifacts, platform: "ios" | "android", token: string): Promise<string> {
  const device = await artifacts.registerNotificationDevice(platform, token);
  if (retired.has(artifacts)) await artifacts.revokeNotificationDevice(device.id, "signed_out").catch(() => undefined);
  else held.set(artifacts, device.id);
  return device.id;
}

/**
 * Stops push to this phone for the sign-in `from` gives up (an organization switch, sign-out). A Gateway that does not
 * answer leaves the device to expire there.
 */
export async function revokePushDevice(from: Artifacts | null | undefined): Promise<void> {
  if (!from) return;
  retired.add(from);
  const id = held.get(from);
  if (id === undefined) return;
  held.delete(from);
  await from.revokeNotificationDevice(id, "signed_out").catch(() => undefined);
}
