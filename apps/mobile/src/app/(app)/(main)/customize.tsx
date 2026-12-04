import { useCallback, useMemo, useState, type ReactNode } from "react";
import { StyleSheet, View } from "react-native";
import { CustomizeProvider, customizeTabs, type CustomizeTab } from "@/customize-tabs";
import Agents from "./agents";
import Integrations from "./integrations";
import ModelCatalog from "./model-catalog";
import Skills from "./skills";

const pages: Record<CustomizeTab, () => ReactNode> = {
  connectors: () => <Integrations />,
  skills: () => <Skills />,
  models: () => <ModelCatalog />,
  agents: () => <Agents />,
};

/**
 * Customize, from the drawer: Connectors, Skills, Models and Agents as tabs of one page. A tab shows its page in place;
 * a page opened once stays mounted (hidden), so going back to it shows what it loaded, with no spinner.
 */
export default function Customize() {
  const [tab, setTab] = useState<CustomizeTab>("connectors");
  const [opened, setOpened] = useState<ReadonlySet<CustomizeTab>>(() => new Set([tab]));
  const select = useCallback((next: CustomizeTab) => {
    setTab(next);
    setOpened((seen) => (seen.has(next) ? seen : new Set(seen).add(next)));
  }, []);
  const value = useMemo(() => ({ tab, select }), [tab, select]);
  return (
    <CustomizeProvider value={value}>
      {customizeTabs.map(({ id }) =>
        opened.has(id) ? (
          <View key={id} style={[styles.page, id !== tab && styles.hidden]}>
            {pages[id]()}
          </View>
        ) : null,
      )}
    </CustomizeProvider>
  );
}

const styles = StyleSheet.create({
  page: { flex: 1 },
  hidden: { display: "none" },
});
