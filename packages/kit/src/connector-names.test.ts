import { expect, it } from "vitest";
import { connectorName, connectorPresentation, connectorPurpose, rememberConnector } from "./connector-names";

it("uses the catalog for a connector unknown to this build", () => {
  const icon = { path: "M0 0L1 1Z", hex: "123456" };
  const entry = { name: "new-id", displayName: "SkyDB", category: "Weather", purpose: "Read forecasts", icon };
  rememberConnector(entry);
  expect(connectorName(entry.name)).toBe("SkyDB");
  expect(connectorPurpose(entry.name)).toBe("Read forecasts");
  expect(connectorPresentation(entry.name)).toEqual(entry);
  rememberConnector({ ...entry, icon: null });
  expect(connectorPresentation(entry.name)?.icon).toBeNull();
});
