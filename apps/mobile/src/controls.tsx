import type { ComponentProps } from "react";
import { Platform, StyleSheet, TextInput as NativeTextInput } from "react-native";
import { fieldColors } from "@/field-colors";
import { useTheme } from "@/theme";

// React Native's text field in the theme's colors, and the switch (`switch.tsx`, Material 3's on Android). Left alone,
// iOS draws the switch green and the caret blue, and brand v4 puts no hue on a control (brand/v4.0/identity/color.md).
// Use these, not react-native's (controls.test.ts checks). Their colors are not props, so a call site cannot put a hue
// back. A string color already on the style is the caret and the handles. Android's selection stays theme.selection.

export { Switch } from "@/switch";

type FieldProps = ComponentProps<typeof NativeTextInput>;

/** The text color on a style object or a style array, after React Native flattens it. Later entries win. */
function writtenColor(style: FieldProps["style"]): string | undefined {
  const flat = StyleSheet.flatten(style);
  if (flat == null || !("color" in flat)) return undefined;
  return typeof flat.color === "string" ? flat.color : undefined;
}

/** A text field whose caret and handles follow the text's color. Android's selection stays the theme's 20% ink. */
export function TextInput(props: Omit<FieldProps, "selectionColor" | "cursorColor" | "selectionHandleColor">) {
  const theme = useTheme();
  const colors = fieldColors(writtenColor(props.style), theme, Platform.OS);
  return (
    <NativeTextInput
      {...props}
      selectionColor={colors.selectionColor}
      cursorColor={colors.cursorColor}
      selectionHandleColor={colors.selectionHandleColor}
    />
  );
}
