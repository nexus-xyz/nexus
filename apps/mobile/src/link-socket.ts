import type { LinkSocket } from "@nexus/kit/link/device-link";

/** React Native's WebSocket, which takes headers as its third argument on iOS and Android alike. */
type NativeSocket = new (url: string, protocols: null, options?: { headers: Record<string, string> }) => LinkSocket;

/**
 * The platform's WebSocket for a device link: Gateway's relay leg at the address and with the headers the kit's
 * `computerLinkConnect` gives, or a computer's direct private address from its `hello` (no headers: the link's own
 * handshake authenticates both ends). The kit builds the request; this only opens it.
 */
export function openLinkSocket(url: string, headers?: Record<string, string>): LinkSocket {
  return new (WebSocket as unknown as NativeSocket)(url, null, headers ? { headers } : undefined);
}
