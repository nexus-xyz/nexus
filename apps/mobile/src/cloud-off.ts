import { CoreError } from "@nexus/kit";

/**
 * What the phone says when this person can't use cloud sessions here: a plain fact in the list's place, not an
 * error (App Review 2.1).
 */
export const CLOUD_OFF = "Cloud sessions aren't available in this organization.";

/**
 * Whether Gateway's answer means cloud sessions are off for this person, not that a call failed:
 * - 404: this Gateway has no cloud sessions, so it does not mount the route;
 * - 403 `cloud_not_enabled`: the organization has them off, which Gateway says only when a session starts;
 * - 403 `role_required`: the person's role may not use them, as Gateway's role check says it;
 * - 403 with no code or `forbidden`: a refusal that names nothing to fix.
 * Other 403 codes (a GitHub connection, a repository) say what to fix, so `cloudError` words them.
 */
export function cloudOff(error: unknown): boolean {
  if (!(error instanceof CoreError)) return false;
  if (error.status === 404 || error.code === "cloud_not_enabled") return true;
  return error.status === 403 && (!error.code || error.code === "role_required" || error.code === "forbidden");
}
