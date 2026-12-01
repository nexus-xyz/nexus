import type { RelaySocket } from "@nexus/kit/cloud-relay";

/** React Native's WebSocket, which takes headers as its third argument on iOS and Android alike. */
type NativeSocket = new (url: string, protocols: null, options: { headers: Record<string, string> }) => RelaySocket;

/**
 * The platform's WebSocket for a cloud machine's stream, at the address and with the headers the kit's
 * `cloudMachineConnect` gives (the Gateway sign-in). The kit builds the request; this only opens it.
 */
export function openCloudSocket(url: string, headers: Record<string, string>): RelaySocket {
  return new (WebSocket as unknown as NativeSocket)(url, null, { headers });
}
