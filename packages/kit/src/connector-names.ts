import type { ConnectorSummary } from "./api";

type Presentation = Pick<ConnectorSummary, "name" | "displayName" | "purpose" | "category" | "icon">;

// Chat events carry only an id. Keep presentation data separate from access and account state.
const catalog = new Map<string, Presentation>();

export function replaceConnectorCatalog(entries: Presentation[]) {
  catalog.clear();
  entries.forEach(rememberConnector);
}

export function rememberConnector({ name, displayName, purpose, category, icon }: Presentation) {
  catalog.set(name, { name, displayName, purpose, category, icon });
}

export function connectorPresentation(id: string) {
  return catalog.get(id);
}

export function connectorName(id: string): string {
  return catalog.get(id)?.displayName || id.split(/[-_]/).filter(Boolean)
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1)).join(" ");
}

export function connectorPurpose(id: string, assistant = "Nexus"): string {
  return catalog.get(id)?.purpose || `${assistant} can read it, and each write asks you first.`;
}
