/**
 * Gateway holds remote control sessions: the build turns the phone's side on with `EXPO_PUBLIC_NEXUS_SESSION_SERVER=on`.
 * Off, the phone reads sessions through the sealed path and the device links, as before.
 */
export const sessionServerOn = sessionServerSwitch(process.env.EXPO_PUBLIC_NEXUS_SESSION_SERVER);

export function sessionServerSwitch(value: string | undefined): boolean {
  return value === "on";
}

/** Whether this phone may use the session server now. */
export function sessionServerAllowed(): boolean {
  return sessionServerOn;
}
