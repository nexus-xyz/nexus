import { createContext, useContext } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { haptic } from "@/haptics";
import { LargeTitle } from "@/list";
import { pressedFill, ripple } from "@/press";
import { font, text, useTheme } from "@/theme";

export const customizeTabs = [
  { id: "connectors", label: "Connectors" },
  { id: "skills", label: "Skills" },
  { id: "models", label: "Models" },
  { id: "agents", label: "Agents" },
] as const;
export type CustomizeTab = (typeof customizeTabs)[number]["id"];

const CustomizeContext = createContext<{ tab: CustomizeTab; select: (tab: CustomizeTab) => void } | null>(null);

/** Customize (`customize.tsx`) holds its four pages and the tab that shows. */
export const CustomizeProvider = CustomizeContext.Provider;

/** Whether this page is one of Customize's tabs, which then draws the tabs in place of its own title. */
export function useCustomize() {
  return useContext(CustomizeContext) !== null;
}

/** Customize's title and its tabs. A tab changes the page in place: no push, no new title, no reload. */
export function CustomizeTabs() {
  const theme = useTheme();
  const customize = useContext(CustomizeContext);
  if (!customize) return null;
  return (
    <>
      <LargeTitle>Customize</LargeTitle>
      <View style={styles.tabs} accessibilityRole="tablist">
        {customizeTabs.map(({ id, label }) => {
          const selected = id === customize.tab;
          return (
            <Pressable
              key={id}
              accessibilityRole="tab"
              accessibilityState={{ selected }}
              android_ripple={ripple(theme)}
              onPress={() => {
                if (selected) return;
                haptic("selection");
                customize.select(id);
              }}
              style={({ pressed }) => [styles.tab, selected && { backgroundColor: theme.fill }, pressed && pressedFill(theme)]}
            >
              <Text style={[styles.label, { color: selected ? theme.foreground : theme.muted }]}>{label}</Text>
            </Pressable>
          );
        })}
      </View>
    </>
  );
}

const styles = StyleSheet.create({
  tabs: { flexDirection: "row", flexWrap: "wrap", gap: 4 },
  tab: { minHeight: 44, justifyContent: "center", paddingHorizontal: 10, paddingVertical: 6, borderRadius: 22, overflow: "hidden" },
  label: { ...text.secondary, fontFamily: font.medium },
});
