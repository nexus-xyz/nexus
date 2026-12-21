import { expect, it, vi } from "vitest";

vi.mock("react-native", () => ({ Platform: { OS: "ios", Version: "27.0" } }));

const { redirectSystemPath } = await import("./app/+native-intent");
const open = (path: string) => redirectSystemPath({ path, initial: true });

it.each([
  "nexus://connect#invite=v1.secret",
  "xyz.nexus.app://connect/#invite=v1.secret",
  "exp://127.0.0.1:8081/--/connect#invite=v1.secret",
  "/connect#invite=v1.secret",
])("opens the app from a computer's pairing link, without its secret: %s", (path) => {
  expect(open(path)).toBe("/");
});

it("leaves every other link to the router", () => {
  expect(open("nexus://pages")).toBe("nexus://pages");
  expect(open("/cloud-sessions/cm_1?thread=t_1")).toBe("/cloud-sessions/cm_1?thread=t_1");
});
