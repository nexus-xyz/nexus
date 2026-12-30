import { expect, it, vi } from "vitest";

// Keys stop only on Gateway's definite `endToEnd: false`: an unknown answer keeps the sealed path.

vi.mock("react-native", () => ({ AppState: { addEventListener: () => ({ remove: () => undefined }) } }));
vi.mock("./auth", () => ({ useAuth: () => ({}) }));
vi.mock("./server-consent", () => ({ consentHeaders: async () => [] }));
vi.mock("./server-identity", () => ({ phoneIdentity: async () => ({}) }));

const { keysMove, readEndToEnd } = await import("./end-to-end-org");

it("stops keys only when Gateway says the organization is not end-to-end", () => {
  expect([true, false, undefined].map(keysMove)).toEqual([true, false, true]);
});

it("asks Gateway again after a failed read, and not after an answer", async () => {
  const readServerConsent = vi.fn()
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce(undefined)
    .mockResolvedValue({ acceptedAt: null, endToEnd: false });
  const core = { readServerConsent } as never;
  await readEndToEnd(core, "https://gw.example");
  await readEndToEnd(core, "https://gw.example");
  await readEndToEnd(core, "https://gw.example");
  await readEndToEnd(core, "https://gw.example");
  expect(readServerConsent).toHaveBeenCalledTimes(3);
});
