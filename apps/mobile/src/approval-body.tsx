import { Pressable, StyleSheet, Text, View } from "react-native";
import { FOLDED_ROWS, folds, type PreviewBody } from "./approval-preview";
import { haptic } from "./haptics";
import { Markdown } from "./markdown";
import { font, mono, text, type Theme } from "./theme";

const ROW_HEIGHT = 18;
const PAD = 10;

/**
 * What the request would do, as the desktop's card shows it (`Request.tsx`): a command or the tool's input in a code
 * box, an edit as its lines (added ones filled), a plan as Markdown. Long lines wrap, so nothing hides to the side.
 * A body longer than [`FOLDED_ROWS`] shows its first rows and "Show the full request"; the card keeps Allow off until
 * it is open. Nothing is ever cut: open, the box grows to all of it.
 */
export function ApprovalBody({ body, theme, open, onOpen }: { body: PreviewBody; theme: Theme; open: boolean; onOpen: () => void }) {
  const folded = folds(body) && !open;
  return (
    <View>
      <View
        style={[styles.box, folded && styles.folded, { backgroundColor: theme.grouped }]}
        accessibilityLabel={folded ? "The start of the request. Show the full request to read the rest." : "The full request"}
        testID="approval-body"
      >
        {body.kind === "plan" ? (
          <Markdown source={body.text} />
        ) : body.kind === "diff" ? (
          body.rows.map((row, i) => (
            <Text key={i} selectable style={[styles.code, { color: row.sign === "+" ? theme.foreground : theme.tertiary, backgroundColor: row.sign === "+" ? theme.fill : undefined }]}>
              {`${row.sign === "-" ? "−" : row.sign} ${row.text}`}
            </Text>
          ))
        ) : (
          <Text selectable style={[styles.code, { color: theme.foreground }]}>
            {body.kind === "command" ? `$ ${body.text}` : body.text}
          </Text>
        )}
      </View>
      {folded ? (
        <Pressable
          onPress={() => { haptic("tap"); onOpen(); }}
          style={styles.more}
          accessibilityRole="button"
          accessibilityHint="Shows all of the request. Allow is available once you have opened it."
          testID="approval-show-full"
        >
          <Text style={[styles.moreText, { color: theme.foreground }]}>Show the full request</Text>
        </Pressable>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  box: { padding: PAD, borderRadius: 10, borderCurve: "continuous" },
  // Whole rows only, so the last row shown is never cut through the middle.
  folded: { maxHeight: FOLDED_ROWS * ROW_HEIGHT + PAD * 2, overflow: "hidden" },
  code: { fontFamily: mono, fontSize: 12, lineHeight: ROW_HEIGHT },
  more: { minHeight: 36, justifyContent: "center" },
  moreText: { ...text.sm, fontFamily: font.medium, textDecorationLine: "underline" },
});
