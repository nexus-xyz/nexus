import { expect, it } from "vitest";
import { connectorName, connectorPresentation, connectorPurpose, rememberConnector, replaceConnectorCatalog } from "./connector-names";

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

it("uses built-in names and purposes until the catalog provides them", () => {
  expect(connectorName("github")).toBe("GitHub");
  expect(connectorPurpose("gmail")).toBe("It reads your mail; sending asks first.");
  expect(connectorPurpose("toString", "Ada")).toBe("Ada can read it, and each write asks you first.");

  try {
    rememberConnector({ name: "github", displayName: " ", purpose: "Check pull request status" });
    expect(connectorName("github")).toBe("GitHub");
    expect(connectorPurpose("github")).toBe("Check pull request status");
  } finally {
    replaceConnectorCatalog([]);
  }
});
