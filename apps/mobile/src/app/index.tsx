import { Redirect } from "expo-router";
import { useAuth } from "@/auth";
import { GUEST_ENABLED } from "@/guest";

/** The app opens on a new chat's composer, never on the last session. */
export default function Index() {
  const { core } = useAuth();
  if (!core) return <Redirect href={GUEST_ENABLED ? "/guest" : "/sign-in"} />;
  return <Redirect href="/session/new" />;
}
