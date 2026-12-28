import type { CoreClient } from "@nexus/kit";
import { webSocketTransport } from "@nexus/kit/protocol/client";
import { CLIENT } from "./auth";
import { CoreSession, type OpenCoreSession } from "./core-session";

type NativeSocket = new (url: string, protocols: null, options: { headers: Record<string, string> }) => WebSocket;

/**
 * Opens cloud sessions over the core protocol, with the phone's own WebSocket. React Native always names an `Origin`,
 * by default the server's own address, which Gateway refuses as a page it does not know. So it names `web`, the Nexus
 * web address this sign-in belongs to.
 */
export const coreSessions = (core: CoreClient, web: string): OpenCoreSession => (session, after, on) => {
  class Socket {
    constructor(url: string) {
      return new (WebSocket as unknown as NativeSocket)(url, null, { headers: { origin: web } });
    }
  }
  try {
    return core.coreConnect((url, token) =>
      new CoreSession(session, after, { transport: webSocketTransport(url, Socket as unknown as new (url: string) => WebSocket), token, version: CLIENT.split("/")[1]! }, on));
  } catch {
    return undefined;
  }
};
