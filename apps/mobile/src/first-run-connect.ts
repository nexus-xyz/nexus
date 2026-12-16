import type { DeviceTrustMode } from "@nexus/kit/device-trust";

/**
 * Right after a sign-in, a person with no computer connected lands on Connect a computer instead of finding it under
 * Settings › Connections › Computers. Nothing about pairing changes: the scan and the code comparison stay the way in.
 * Only a sign-in made in this run counts, not an app start with a kept sign-in.
 */
let signedIn = false;

/** A sign-in finished in this run of the app. */
export function noteSignIn(): void {
  signedIn = true;
}

/** Whether a sign-in finished in this run and has not been routed yet. */
export function signedInNow(): boolean {
  return signedIn;
}

/** Takes the sign-in: only the first check after it routes. */
export function takeSignIn(): boolean {
  const was = signedIn;
  signedIn = false;
  return was;
}

export interface FirstRunReads {
  /** This phone's device: the list's trust mode, and whether Gateway lists this phone as trusted. */
  phone(): Promise<{ trust: DeviceTrustMode; trusted: boolean }>;
  /** How many computers Gateway lists for the person. */
  computers(): Promise<number>;
}

/**
 * Whether the person has no computer connected, so Connect a computer opens. When Gateway vouches for the person's
 * devices, computers show up with no scan, so it never opens. A phone no device approved yet has no computer.
 */
export async function needsFirstComputer(reads: FirstRunReads): Promise<boolean> {
  const phone = await reads.phone();
  if (phone.trust === "gateway") return false;
  if (!phone.trusted) return true;
  return (await reads.computers()) === 0;
}
