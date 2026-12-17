/**
 * Gateway's session server on the platform (`@nexus/kit/session-server`): one client per signed-in account, its socket
 * opened with this phone's device key and proof, closed in the background and resumed in the foreground, and checked
 * again on a network change. The device links take it as their carrier (`use-computer-links.ts`), so requests,
 * commands and control go through it for every computer it knows.
 *
 * It runs only when the build's switch is on (`session-server-switch.ts`).
 */
import type { CoreClient } from "@nexus/kit";
import { type DeviceKey, b64u, sign } from "@nexus/kit/e2e";
import { gatewayOrigin } from "@nexus/kit/link/protocol";
import { thisDevice } from "@nexus/kit/pairing";
import { SessionServerClient } from "@nexus/kit/session-server";
import { sessionServerLiveHeaders } from "@nexus/kit/session-server-protocol";
import { addNetworkStateListener } from "expo-network";
import { useEffect, useSyncExternalStore } from "react";
import { AppState } from "react-native";
import { useAuth } from "./auth";
import type { LinkCarrier } from "./computer-links";
import { createDeviceKey, loadDeviceKey } from "./device-key";
import { DEVICE_NAME } from "./code-reader";
import { openServerSocket } from "./link-socket";
import { forgetDevices, gatewayNow, readDevices } from "./remote-cache";
import { serverCarrier } from "./session-server-carrier";
import { sessionServerOn } from "./session-server-switch";

/** This phone as the session server knows it: its device id, and the key that signs its proof. */
export interface ServerIdentity {
  deviceId: string;
  holder: DeviceKey;
}

export interface SessionServer {
  core: CoreClient;
  connection: SessionServerClient;
  carrier: LinkCarrier;
  /** This phone's device, once a socket opened with it. */
  identity(): ServerIdentity | undefined;
  /** Fresh proof headers for the session server's HTTP reads. */
  proof(): Promise<Record<string, string>>;
}

/** Whether this phone may use the session server now. */
export function sessionServerAllowed(): boolean {
  return sessionServerOn;
}

const owners = new WeakMap<CoreClient, { server: SessionServer; close: () => void }>();

/**
 * This phone's device: its key, and its row in the person's devices (registered now when it has none). A pending row is
 * enough: the person's sign-in and this phone's own consent replace an approval. A revoked one is not.
 */
async function phoneIdentity(core: CoreClient): Promise<ServerIdentity> {
  const holder = (await loadDeviceKey()) ?? (await createDeviceKey());
  let self = thisDevice((await readDevices(core)).devices, holder);
  if (!self) {
    self = thisDevice((await readDevices(core, { fresh: true })).devices, holder);
  }
  if (!self) {
    await core.registerE2eDevice({ name: DEVICE_NAME, encryptionKey: b64u(holder.encryptionKey), signingKey: b64u(holder.signingKey) });
    forgetDevices(core);
    self = thisDevice((await readDevices(core, { fresh: true })).devices, holder);
  }
  if (!self || self.state === "revoked") throw new Error("This phone isn't one of your devices.");
  return { deviceId: self.id, holder };
}

/** The session server of this signed-in client (`core`). */
export function sessionServer(core: CoreClient, gateway: string): SessionServer {
  const held = owners.get(core);
  if (held) return held.server;
  const origin = gatewayOrigin(gateway);
  let identity: ServerIdentity | undefined;
  const proof = async () => {
    identity ??= await phoneIdentity(core);
    const { deviceId, holder } = identity;
    return sessionServerLiveHeaders({ gatewayOrigin: origin, deviceId, now: gatewayNow(core), sign: (message) => sign(holder, message) });
  };
  const connection = new SessionServerClient({
    open: async () => core.computersLiveConnect(await proof(), openServerSocket),
  });
  connection.setForeground(AppState.currentState === "active");
  const foreground = AppState.addEventListener("change", (state) => connection.setForeground(state === "active"));
  let network: string | undefined;
  const networkChanges = addNetworkStateListener((state) => {
    const now = `${state.type ?? ""}:${state.isConnected ?? ""}:${state.isInternetReachable ?? ""}`;
    if (network !== undefined && now !== network && state.isConnected !== false) connection.networkChanged();
    network = now;
  });
  const server: SessionServer = { core, connection, carrier: serverCarrier(connection, sessionServerAllowed), identity: () => identity, proof };
  owners.set(core, {
    server,
    close: () => {
      foreground.remove();
      networkChanges.remove();
      connection.close();
    },
  });
  if (sessionServerAllowed()) connection.start();
  return server;
}

/** Sign-out, or another organization: the socket closes for good. */
export function closeSessionServer(core: CoreClient) {
  owners.get(core)?.close();
  owners.delete(core);
}

/** The signed-in client's session server while this phone may use it, else `undefined`. */
export function useSessionServer(): SessionServer | undefined {
  const { core, gateway } = useAuth();
  const server = core && gateway && sessionServerAllowed() ? sessionServer(core, gateway) : undefined;
  useEffect(() => server?.connection.start(), [server]);
  useSyncExternalStore(
    (listener) => (server ? server.connection.subscribe(listener) : () => {}),
    () => (server ? server.connection.state : undefined),
    () => undefined,
  );
  return server;
}

/** The session server, when it serves sessions now, and the computer that runs `sessionId` there. */
export function useServedSession(sessionId: string): { server: SessionServer; computerId: string } | undefined {
  const server = useSessionServer();
  const computerId = useSyncExternalStore(
    (listener) => (server ? server.connection.subscribe(listener) : () => {}),
    () => (server?.connection.serves ? server.connection.computerOf(sessionId) : undefined),
    () => undefined,
  );
  return server && computerId ? { server, computerId } : undefined;
}
