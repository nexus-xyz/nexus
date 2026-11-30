/**
 * Decides whether a 401 means the sign-in expired. The app retires a token itself when it switches organizations or
 * signs out, and revokes it on the Gateway. A request that was already in flight on that token then gets a 401. That
 * 401 says nothing about the current sign-in, so it must not sign the person out. The first 401 on a live token signs
 * out once: the token is retired with it, so the other requests still in flight on it do nothing.
 */
export function tokenWatch(onExpired: () => void) {
  const retired = new Set<string>();
  return {
    /** The app gives this token up: a 401 on it from now on is expected. */
    retire(token: string) {
      retired.add(token);
    },
    /** A request on `token` got a 401. */
    unauthorized(token: string) {
      if (retired.has(token)) return;
      retired.add(token);
      onExpired();
    },
  };
}
