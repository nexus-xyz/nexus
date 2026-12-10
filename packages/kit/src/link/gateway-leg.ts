/**
 * The phone's leg on Gateway's relay (`GET /v1/computers/{id}/link/connect`): the headers that prove this device is
 * the caller's, signed by its Ed25519 key over the route, the Gateway origin, the computer, the device and the time.
 * Gateway checks them before the upgrade and at each ping. The sign-in header comes from `CoreClient`.
 */
import { base64, linkGatewayProofMessage, rfc3339 } from "./protocol";

export async function linkConnectHeaders(input: {
  gatewayOrigin: string;
  computerId: string;
  deviceId: string;
  /** Gateway's clock now (the client's `serverTime` offset applied), in ms. */
  now: number;
  sign: (message: string) => Promise<Uint8Array>;
}): Promise<Record<string, string>> {
  const issuedAt = rfc3339(input.now);
  const signature = await input.sign(linkGatewayProofMessage({ role: "connect", gatewayOrigin: input.gatewayOrigin, computerId: input.computerId, deviceId: input.deviceId, issuedAt }));
  return { "x-nexus-device-id": input.deviceId, "x-nexus-link-proof": base64(signature), "x-nexus-link-issued-at": issuedAt };
}
