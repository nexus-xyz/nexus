import { expect, it } from "vitest";
import { signInOptions } from "./sign-in-status";

it("keeps the Android clock and battery visible on light and dark sign-in screens (#2242)", () => {
  expect(signInOptions("android", false)).toMatchObject({ statusBarStyle: "dark" });
  expect(signInOptions("android", true)).toMatchObject({ statusBarStyle: "light" });
});

it("leaves the sign-in status bar to iOS", () => {
  expect(signInOptions("ios", false)).not.toHaveProperty("statusBarStyle");
});
