import { replaceConnectorCatalog, type ConnectorSummary } from "@nexus/kit";
import { useSyncExternalStore } from "react";

let revision = 0;
const listeners = new Set<() => void>();

export function updateConnectorCatalog(entries: ConnectorSummary[]) {
  replaceConnectorCatalog(entries);
  revision += 1;
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function useConnectorCatalog() {
  useSyncExternalStore(subscribe, () => revision);
}
