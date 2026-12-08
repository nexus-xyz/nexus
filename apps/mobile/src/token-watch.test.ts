import { describe, expect, it, vi } from "vitest";
import { tokenWatch } from "./token-watch";

describe("tokenWatch", () => {
  it("signs out on a 401 on the current token", () => {
    const expired = vi.fn();
    tokenWatch(expired).unauthorized("tok_a");
    expect(expired).toHaveBeenCalledTimes(1);
  });

  it("ignores a 401 on a token the app gave up (an organization switch or a sign-out)", () => {
    const expired = vi.fn();
    const watch = tokenWatch(expired);
    watch.retire("tok_old");
    watch.unauthorized("tok_old");
    expect(expired).not.toHaveBeenCalled();
    // The new organization's token still signs out when it expires.
    watch.unauthorized("tok_new");
    expect(expired).toHaveBeenCalledTimes(1);
  });

  it("signs out once when several requests on an expired token get a 401", () => {
    const expired = vi.fn();
    const watch = tokenWatch(expired);
    watch.unauthorized("tok_a");
    watch.unauthorized("tok_a");
    watch.unauthorized("tok_a");
    expect(expired).toHaveBeenCalledTimes(1);
  });
});
