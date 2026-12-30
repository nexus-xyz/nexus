import { Redirect } from "expo-router";
import { useAuth } from "@/auth";
import { connectionIntent } from "@/connection-intent";
import { GUEST_ENABLED } from "@/guest";

/** The app opens on a new chat's composer, never on the last session. */
export default function Index() {
  const { core } = useAuth();
  const pairing = connectionIntent();
  // A computer pairing link needs an account even when guest mode is enabled.
  if (!core) return <Redirect href={GUEST_ENABLED && !pairing ? "/guest" : "/sign-in"} />;
  return <Redirect href={pairing ? "/connect" : "/session/new"} />;
}
