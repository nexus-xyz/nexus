import type { CoreClient } from "@nexus/kit";
import { type Transport, webSocketTransport } from "@nexus/kit/protocol/client";
import { CLIENT } from "./auth";
import { CoreSession, type OpenCoreSession } from "./core-session";
import { type OpenSessionCalls, SessionCalls } from "./core-session-calls";

type NativeSocket = new (url: string, protocols: null, options: { headers: Record<string, string> }) => WebSocket;

interface Connection { transport: Transport; token: string; version: string }

/**
 * A connection to Gateway's core protocol, with the phone's own WebSocket. React Native always names an `Origin`, by
 * default the server's own address, which Gateway refuses as a page it does not know. So it names `web`, the Nexus web
 * address this sign-in belongs to. Undefined for a Gateway address it cannot use.
 */
function connect<T>(core: CoreClient, web: string, open: (connection: Connection) => T): T | undefined {
  class Socket {
    constructor(url: string) {
      return new (WebSocket as unknown as NativeSocket)(url, null, { headers: { origin: web } });
    }
  }
  try {
    return core.coreConnect((url, token) =>
      open({ transport: webSocketTransport(url, Socket as unknown as new (url: string) => WebSocket), token, version: CLIENT.split("/")[1]! }));
  } catch {
    return undefined;
  }
}

/** Follows cloud sessions over the core protocol. */
export const coreSessions = (core: CoreClient, web: string): OpenCoreSession => (session, after, on) =>
  connect(core, web, (connection) => new CoreSession(session, after, connection, on));

/** Makes calls on cloud sessions over the core protocol, for a screen that does not follow the session. */
export const coreSessionCalls = (core: CoreClient, web: string): OpenSessionCalls => (session) =>
  connect(core, web, (connection) => new SessionCalls(session, connection));
