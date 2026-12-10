//! Find in a Code session (Ctrl+F, Cmd+F on macOS), as the Nexus app's (`find-bar.tsx`,
//! `find-logic.ts` and `find-marks.ts`): a bar over the transcript that finds text in the whole session, its older pages
//! too. It opens at the newest match. Enter and Shift+Enter (or the arrows) step through the matches, each scrolled to
//! and marked as the one shown; F3 and Mod+G (Shift for the previous) do too, and with find closed they open it again
//! with the last query. Esc closes it, leaves open what it opened for the match shown, so the match stays in view, and
//! gives the message box its focus back. Alt+C, Alt+W and Alt+R flip the bar's toggles (match case, whole word,
//! regular expression); a pattern that does not parse keeps the last good matches and says why under the field.
//!
//! It reads every part of the session (`find_parts`): your prompts, the agent's answers and thinking, each tool call's
//! summary and output, errors, and what each sub-agent was asked and did. A linked session's messages stay out. The
//! scope (`Scope`) narrows that to messages and answers, tools, or thinking, and the footer splits the count by kind
//! (`breakdown`). It counts in the stored text, so a block the list has not drawn is found too, and marks what is
//! drawn: an answer shows its Markdown rendered, so where it draws fewer matches than it holds, its last drawn one stands
//! in for the one shown. The matching is a compiled `Query` (`find_query.rs`). With its default options it is the
//! chat's (`find_bar.rs`'s `find_ranges`: any case, the text as typed), compared in NFC.
//!
//! A pass that would read more than `BACKGROUND_BYTES` of text not counted before counts on the background executor;
//! a result for an older query is dropped.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::text::{RangeHighlight, TextViewState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use smallvec::{SmallVec, smallvec};

use super::code_dock::{MenuTrigger, menu_box, menu_row};
use super::code_view::CodeView;
use super::find_bar::{Bar, BarOptions, Toggle, find_bar, mark_colors, reveal_bounds, step};
use super::find_query::{FindOptions, Query};
use super::find_reveal::Opening;
use super::{View, Workspace, glyph};
use crate::code::Block;
use crate::palette::Palette;

/// How many frames a step waits for its block to be laid out (after find opened what hid it) and its answer's text view
/// to be made, before it gives up scrolling to it.
const REVEAL_TRIES: u8 = 12;

/// A pass that reads more text not counted before than this counts on the background executor.
const BACKGROUND_BYTES: usize = 4 << 20;

/// Which part of a block a match sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Part {
    /// Your message.
    Prompt,
    /// The agent's answer.
    Answer,
    Thinking,
    /// A tool row's summary ("Read crates/auth/src/login.rs").
    ToolCall,
    /// What a call gave back, or what a failed one said.
    ToolOutput,
    /// An error and what the agent printed with it.
    Error,
    /// What a sub-agent was asked.
    Agent,
}

impl Part {
    /// The footer's name for `count` matches in this part: "1 answer", "9 tool output".
    fn count_label(self, count: usize) -> String {
        let (one, many) = match self {
            Part::Prompt => ("message", "messages"),
            Part::Answer => ("answer", "answers"),
            Part::Thinking => ("thinking", "thinking"),
            Part::ToolCall => ("tool call", "tool calls"),
            Part::ToolOutput => ("tool output", "tool output"),
            Part::Error => ("error", "errors"),
            Part::Agent => ("sub-agent task", "sub-agent tasks"),
        };
        format!("{count} {}", if count == 1 { one } else { many })
    }
}

/// What find reads: everything, or one kind of part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(super) enum Scope {
    #[default]
    Everywhere,
    /// Your messages and the agent's answers: what find read before it read the rest.
    MessagesAndAnswers,
    /// Tool calls, their output, and what sub-agents were asked.
    Tools,
    Thinking,
}

impl Scope {
    /// The scope menu's rows, in order.
    pub(super) const ALL: [Scope; 4] = [
        Scope::Everywhere,
        Scope::MessagesAndAnswers,
        Scope::Tools,
        Scope::Thinking,
    ];

    /// What the scope chip and its menu say.
    pub(super) fn label(self) -> &'static str {
        match self {
            Scope::Everywhere => "Everywhere",
            Scope::MessagesAndAnswers => "Messages and answers",
            Scope::Tools => "Tools",
            Scope::Thinking => "Thinking",
        }
    }

    /// Whether this scope reads `part`. Errors are read only Everywhere.
    pub(super) fn holds(self, part: Part) -> bool {
        match self {
            Scope::Everywhere => true,
            Scope::MessagesAndAnswers => matches!(part, Part::Prompt | Part::Answer),
            Scope::Tools => matches!(part, Part::ToolCall | Part::ToolOutput | Part::Agent),
            Scope::Thinking => part == Part::Thinking,
        }
    }
}

/// One place the text sits: the `occurrence`th (from 0) in part `part` of block `block`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FindMatch {
    pub block: usize,
    pub part: Part,
    pub occurrence: usize,
}

/// The parts of a block find reads, with their text; empty for a block it skips. A linked session's message is skipped;
/// a sub-agent's block reads as the block it holds.
pub(super) fn find_parts(block: &Block) -> SmallVec<[(Part, &str); 2]> {
    let mut parts = SmallVec::new();
    match block {
        Block::User { text, from: None, .. } => parts.push((Part::Prompt, text.as_str())),
        Block::Text(text) => parts.push((Part::Answer, text.as_str())),
        Block::Thinking(text, _) => parts.push((Part::Thinking, text.as_str())),
        Block::Tool {
            summary, call, error, ..
        } => {
            parts.push((Part::ToolCall, summary.as_str()));
            let output = error
                .as_deref()
                .or_else(|| call.output.as_ref().map(|output| output.text.as_str()));
            if let Some(output) = output {
                parts.push((Part::ToolOutput, output));
            }
        }
        Block::Error(text, detail) => {
            parts.push((Part::Error, text.as_str()));
            if let Some(detail) = detail {
                parts.push((Part::Error, detail.as_str()));
            }
        }
        Block::Agent(row) => {
            if let Some(prompt) = &row.prompt {
                parts.push((Part::Agent, prompt.as_str()));
            }
        }
        Block::Inside { block, .. } => return find_parts(block),
        _ => {}
    }
    parts
}

/// Every place `query` sits in the blocks find reads, oldest first (`findMatches`).
#[cfg(test)]
pub(super) fn find_matches(blocks: &[Block], query: &str, scope: Scope) -> Vec<FindMatch> {
    let query = Query::new(query, FindOptions::default()).expect("a plain query compiles");
    let parts = blocks.iter().enumerate().flat_map(|(ix, block)| {
        find_parts(block)
            .into_iter()
            .filter(|(part, _)| scope.holds(*part))
            .map(move |(part, text)| (ix, part, text))
    });
    matches_by(parts, |_, _, text| query.ranges(text).len())
}

/// The text of a message or an answer in a sub-agent's view, where only its part shows: its answers, its task and the
/// lead's messages to it (`CodeView::focus`). `place`: where a block draws there, None when it does not.
pub(super) fn focused_text(block: &Block, place: Option<usize>) -> Option<&str> {
    place?;
    match block.inner() {
        Block::Agent(row) => row.prompt.as_deref(),
        Block::User { text, .. } | Block::Text(text) => Some(text),
        _ => None,
    }
}

/// The parts find reads in a sub-agent's view, where only its part shows (`CodeView::focus`). The lead's messages to it
/// read as prompts. `place`: where a block draws there, None when it does not.
pub(super) fn focused_parts(block: &Block, place: Option<usize>) -> SmallVec<[(Part, &str); 2]> {
    if place.is_none() {
        return SmallVec::new();
    }
    match block.inner() {
        Block::User { text, .. } => smallvec![(Part::Prompt, text.as_str())],
        inner => find_parts(inner),
    }
}

/// The matches, `parts` being each part find reads (its block, its kind, its text), in order, `count` how many
/// matches a part holds. Two texts of one kind in a block (an error and its detail) number their matches on.
fn matches_by<'a>(
    parts: impl IntoIterator<Item = (usize, Part, &'a str)>,
    mut count: impl FnMut(usize, Part, &str) -> usize,
) -> Vec<FindMatch> {
    let mut found = Vec::new();
    let mut last: Option<(usize, Part)> = None;
    let mut next = 0;
    for (block, part, text) in parts {
        if last != Some((block, part)) {
            last = Some((block, part));
            next = 0;
        }
        let count = count(block, part, text);
        found.extend((next..next + count).map(|occurrence| FindMatch {
            block,
            part,
            occurrence,
        }));
        next += count;
    }
    found
}

/// How many matches each part holds, in the parts' order, without the empty ones.
pub(super) fn part_counts(matches: &[FindMatch]) -> Vec<(Part, usize)> {
    let mut counts: std::collections::BTreeMap<Part, usize> = std::collections::BTreeMap::new();
    for found in matches {
        *counts.entry(found.part).or_insert(0) += 1;
    }
    counts.into_iter().collect()
}

/// The footer's split of the count by kind: "11 answers · 9 tool output · 3 thinking". Empty with no match.
pub(super) fn breakdown(counts: &[(Part, usize)]) -> String {
    counts
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(part, count)| part.count_label(*count))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// What the other scopes hold, for a scope that holds no match: each other scope with its count, in the menu's order,
/// without the empty ones. `counts`: how many matches each part holds, in every scope.
pub(super) fn other_scopes(counts: &[(Part, usize)], scope: Scope) -> Vec<(Scope, usize)> {
    Scope::ALL
        .into_iter()
        .filter(|other| *other != scope)
        .map(|other| {
            let count = counts
                .iter()
                .filter(|(part, _)| other.holds(*part))
                .map(|(_, count)| count)
                .sum();
            (other, count)
        })
        .filter(|(_, count)| *count > 0)
        .collect()
}

/// The bar's count: "3 of 12", "No matches" for none, "Searching… 12" while the older pages are read, with the matches
/// found so far. Empty with no text (`countLabel`). `at` is the place of the match shown.
pub(super) fn count_label(query: &str, at: Option<usize>, count: usize, searching: bool) -> String {
    if query.is_empty() {
        String::new()
    } else if searching && count > 0 {
        format!("Searching… {count}")
    } else if searching {
        "Searching…".into()
    } else if count == 0 {
        "No matches".into()
    } else {
        format!("{} of {}", at.map_or(0, |at| at + 1), count)
    }
}

/// The drawn place of the `occurrence`th match among `drawn`: the last one drawn stands in when it draws fewer
/// (`find-marks.ts`'s `placeOf`).
pub(super) fn place_of(drawn: &[Range<usize>], occurrence: usize) -> Option<Range<usize>> {
    drawn.get(occurrence.min(drawn.len().checked_sub(1)?)).cloned()
}

/// What a key in the find field does, before the session sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldKey {
    /// Esc: find closes.
    Close,
    /// Up and Down: the previous or next match.
    Step(isize),
    /// Alt+C, Alt+W, Alt+R: a toggle flips.
    Toggle(Toggle),
}

/// The find field's own keys: Esc, Up and Down with no modifier, and Alt (alone) with C, W or R. None for any other
/// key, which goes on to the session.
pub(super) fn field_key(keystroke: &Keystroke) -> Option<FieldKey> {
    let modifiers = &keystroke.modifiers;
    let plain = !modifiers.modified();
    let alt = modifiers.alt && !modifiers.control && !modifiers.platform && !modifiers.shift && !modifiers.function;
    match keystroke.key.as_str() {
        "escape" if plain => Some(FieldKey::Close),
        "up" if plain => Some(FieldKey::Step(-1)),
        "down" if plain => Some(FieldKey::Step(1)),
        "c" if alt => Some(FieldKey::Toggle(Toggle::Case)),
        "w" if alt => Some(FieldKey::Toggle(Toggle::Word)),
        "r" if alt => Some(FieldKey::Toggle(Toggle::Regex)),
        _ => None,
    }
}

/// What a window keeps of its Code sessions' find: the toggles, the scope, and the last query (for Find next with find
/// closed). Each session's find starts with them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Kept {
    pub options: FindOptions,
    pub scope: Scope,
    pub query: String,
}

/// Find's state in the open Code session. A new session's view starts it closed and empty.
#[derive(Default)]
pub(super) struct CodeFind {
    pub open: bool,
    input: Option<(Entity<InputState>, Subscription)>,
    query: String,
    /// The bar's toggles.
    options: FindOptions,
    /// `query` compiled with `options`.
    compiled: Query,
    /// What find reads.
    scope: Scope,
    /// New with each query: a mark painted for an older one is painted again.
    version: u64,
    /// What `matches` was found for: the query, the scope and the transcript as read.
    stamp: u64,
    /// The matches in the scope.
    matches: Vec<FindMatch>,
    /// How many matches each part holds, in every scope: the footer's split, and what the other scopes hold.
    counts: Vec<(Part, usize)>,
    /// How many matches each part of each block holds, in the scope.
    per_block: HashMap<(usize, Part), usize>,
    /// The match shown: its block counted from the first block the view ever showed (blocks an older page puts above
    /// do not move it), its part and its occurrence.
    shown: Option<(isize, Part, usize)>,
    /// Scroll to the match shown, for so many more frames, until its text view takes the request.
    reveal: u8,
    /// The block just scrolled to: the next frame moves it off the top edge, under the bar.
    settle: Option<usize>,
    /// Each part's count, kept while its text and the query stay as they were, by (anchor, part, which text of that
    /// part in the block): (text length, count).
    cache: HashMap<CacheKey, (usize, usize)>,
    /// The count running on the background executor, and the query version it counts for.
    counting: Option<(u64, Task<()>)>,
    /// The answers' text views with marks painted, and what they were painted for.
    painted: HashMap<EntityId, (WeakEntity<TextViewState>, u64)>,
    /// What find opened to show the match shown (`find_reveal.rs`), outermost first.
    pub opened: Vec<Opening>,
    /// Why the regular expression typed does not parse. `compiled` stays the last good one meanwhile.
    error: Option<String>,
    /// The scope menu is open.
    scope_menu: bool,
}

/// A part's place in `CodeFind::cache`: its block's anchor, its kind, and which text of that kind in the block.
type CacheKey = (isize, Part, u8);

impl CodeFind {
    fn at(&self, shifted: usize) -> Option<usize> {
        let (anchor, part, occurrence) = self.shown?;
        let block = usize::try_from(anchor + shifted as isize).ok()?;
        self.matches.iter().position(|found| {
            *found
                == FindMatch {
                    block,
                    part,
                    occurrence,
                }
        })
    }

    /// The occurrence shown in part `part` of block `ix`, if the match shown is there.
    fn shown_in(&self, ix: usize, part: Part, shifted: usize) -> Option<usize> {
        let (anchor, shown_part, occurrence) = self.shown?;
        (anchor + shifted as isize == ix as isize && shown_part == part).then_some(occurrence)
    }

    /// Whether part `part` of block `ix` holds a match in the scope.
    fn holds(&self, ix: usize, part: Part) -> bool {
        self.per_block.contains_key(&(ix, part))
    }

    /// Show `found`, by its anchor.
    fn show(&mut self, found: FindMatch, shifted: usize) {
        self.shown = Some((found.block as isize - shifted as isize, found.part, found.occurrence));
        self.reveal = REVEAL_TRIES;
    }

    /// Whether a count runs on the background executor.
    fn counting(&self) -> bool {
        self.counting.is_some()
    }

    fn active(&self) -> bool {
        self.open && !self.query.is_empty()
    }

    /// The query, compiled with the bar's options.
    pub(super) fn query(&self) -> &Query {
        &self.compiled
    }

    /// Close find. What it opened for the match shown stays open, now the person's, so the match stays in view and
    /// the transcript does not move. Returns the texts it marked, for the caller to clear.
    fn close(&mut self) -> HashMap<EntityId, (WeakEntity<TextViewState>, u64)> {
        self.open = false;
        self.scope_menu = false;
        self.opened.clear();
        std::mem::take(&mut self.painted)
    }
}

impl CodeView {
    /// Show `found`: open what hides it, close what find opened for the match before, and scroll to it.
    fn show_match(&mut self, found: FindMatch) {
        self.reveal_match(found);
        self.find.show(found, self.shifted);
    }

    /// The marks in your message at block `ix`, as its text draws them.
    pub(super) fn find_marks(&self, ix: usize, text: &str) -> Vec<(Range<usize>, HighlightStyle)> {
        self.find_marks_in(ix, Part::Prompt, text)
    }

    /// The marks in part `part` of block `ix`, drawn as `text`.
    pub(super) fn find_marks_in(&self, ix: usize, part: Part, text: &str) -> Vec<(Range<usize>, HighlightStyle)> {
        let find = &self.find;
        if !find.active() || !find.holds(ix, part) {
            return Vec::new();
        }
        let (plain, strong) = mark_colors();
        let drawn = find.compiled.ranges(text);
        let shown = find
            .shown_in(ix, part, self.shifted)
            .and_then(|occurrence| place_of(&drawn, occurrence));
        drawn
            .into_iter()
            .map(|range| {
                let color = if shown.as_ref() == Some(&range) { strong } else { plain };
                let style = HighlightStyle {
                    background_color: Some(color),
                    ..Default::default()
                };
                (range, style)
            })
            .collect()
    }
}

impl Workspace {
    pub(super) fn open_code_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kept = self.find.code.clone();
        let View::Code(view) = &mut self.view else { return };
        let find = &mut view.find;
        if find.input.is_none() {
            // This session's first find: the window's toggles and scope.
            find.options = kept.options;
            find.scope = kept.scope;
            let input =
                cx.new(|cx| InputState::new(window, cx).placeholder(format!("Find in the session ({})", key())));
            let subscription = cx.subscribe_in(&input, window, |this, state, event: &InputEvent, _, cx| match event {
                InputEvent::Change => {
                    let query = state.read(cx).value().to_string();
                    this.code_find_typed(query, cx);
                }
                InputEvent::PressEnter { shift, .. } => this.code_find_step(if *shift { -1 } else { 1 }, cx),
                _ => {}
            });
            find.input = Some((input, subscription));
        }
        if !find.open {
            // Opened again: the newest match, as a new search.
            find.open = true;
            find.stamp = 0;
            find.shown = None;
        }
        if let Some((input, _)) = &find.input {
            input.update(cx, |state, cx| {
                state.select_all(window, cx);
                state.focus(window, cx);
            });
        }
        cx.notify();
    }

    pub(super) fn close_code_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        let find = &mut view.find;
        if !find.open {
            return;
        }
        for (text, _) in find.close().into_values() {
            if let Some(text) = text.upgrade() {
                text.update(cx, |state, cx| state.clear_range_highlights(cx));
            }
        }
        self.focus_composer(window, cx);
        cx.notify();
    }

    /// Esc, the arrows and Alt+C, W and R in the find field, before the session sees them: Esc there closes find, not
    /// the agent's turn, and the Alt keys flip the toggles. True when it took the key.
    pub(super) fn code_find_key(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let View::Code(view) = &self.view else { return false };
        let Some((input, _)) = view.find.input.as_ref().filter(|_| view.find.open) else {
            return false;
        };
        if !input.focus_handle(cx).is_focused(window) {
            return false;
        }
        let Some(key) = field_key(keystroke) else {
            return false;
        };
        match key {
            FieldKey::Close => self.close_code_find(window, cx),
            FieldKey::Step(delta) => self.code_find_step(delta, cx),
            FieldKey::Toggle(toggle) => self.code_find_toggle(toggle, cx),
        }
        true
    }

    fn code_find_typed(&mut self, query: String, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        if query == view.find.query {
            return;
        }
        if !query.is_empty() {
            self.find.code.query = query.clone();
        }
        view.find.query = query;
        self.compile_code_find(cx);
    }

    /// Flip one of the bar's toggles, for this session and the window's next ones.
    fn code_find_toggle(&mut self, toggle: Toggle, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        view.find.options = view.find.options.toggled(toggle);
        self.find.code.options = view.find.options;
        self.compile_code_find(cx);
    }

    /// Compile the query with the toggles and find again. A pattern that does not parse keeps the last good matches,
    /// with its error under the field.
    fn compile_code_find(&mut self, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        let find = &mut view.find;
        match Query::new(&find.query, find.options) {
            Ok(compiled) => {
                find.compiled = compiled;
                find.error = None;
                find.version += 1;
                find.stamp = 0;
                find.shown = None;
                find.cache.clear();
                find.counting = None;
            }
            Err(error) => find.error = Some(error),
        }
        cx.notify();
    }

    /// Read only `scope`, for this session and the window's next ones.
    fn set_code_find_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        let find = &mut view.find;
        find.scope_menu = false;
        if find.scope != scope {
            find.scope = scope;
            // Counted again for the scope, from the cache; the newest match in it shows.
            find.stamp = 0;
            find.shown = None;
            self.find.code.scope = scope;
        }
        cx.notify();
    }

    fn set_code_find_scope_menu(&mut self, open: bool, cx: &mut Context<Self>) {
        if let View::Code(view) = &mut self.view
            && view.find.scope_menu != open
        {
            view.find.scope_menu = open;
            cx.notify();
        }
    }

    pub(super) fn on_find_next(&mut self, _: &super::FindNext, window: &mut Window, cx: &mut Context<Self>) {
        self.find_again(1, window, cx);
    }

    pub(super) fn on_find_previous(&mut self, _: &super::FindPrevious, window: &mut Window, cx: &mut Context<Self>) {
        self.find_again(-1, window, cx);
    }

    /// Find next or previous: a step while find is open; with it closed, find opens again with the last query.
    fn find_again(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        match &self.view {
            View::Code(view) if view.find.open => self.code_find_step(delta, cx),
            View::Code(_) => self.reopen_code_find(window, cx),
            View::Chat if self.find.open => self.find_step(delta, cx),
            _ => self.open_find(window, cx),
        }
    }

    /// Open find with the window's last query in the field, at its newest match.
    fn reopen_code_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.find.code.query.clone();
        self.open_code_find(window, cx);
        let View::Code(view) = &self.view else { return };
        if last.is_empty() || view.find.query == last {
            return;
        }
        if let Some((input, _)) = &view.find.input {
            input.clone().update(cx, |state, cx| {
                state.set_value(last.clone(), window, cx);
                state.select_all(window, cx);
            });
        }
        self.code_find_typed(last, cx);
    }

    pub(super) fn code_find_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        let shifted = view.shifted;
        let find = &mut view.find;
        if find.matches.is_empty() {
            return;
        }
        let at = step(find.at(shifted).unwrap_or(0), find.matches.len(), delta);
        let found = find.matches[at];
        view.show_match(found);
        cx.notify();
    }

    /// Bring the matches up to date with the query and the transcript, read the older pages while there is text to
    /// find, and scroll to the match shown. Runs at the start of a frame.
    pub(super) fn refresh_code_find(&mut self, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        if !view.find.active() {
            return;
        }
        // The whole session: the pages before the first one shown are read, one after another.
        if view.more && view.reading.is_none() && view.asked_before != view.start {
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                if let Err(error) = this.update(cx, |this, cx| this.read_older_code(cx)) {
                    log::debug!("Find's page read outlived its window: {error}");
                }
            });
        }
        let mut hasher = DefaultHasher::new();
        (
            view.find.version,
            view.find.scope,
            view.blocks.len(),
            view.last_seq,
            view.start,
            view.shifted,
        )
            .hash(&mut hasher);
        let stamp = hasher.finish();
        // While a count for this query runs on the background executor, it finishes first: its end counts again.
        let waiting = view
            .find
            .counting
            .as_ref()
            .is_some_and(|(version, _)| *version == view.find.version);
        if stamp != view.find.stamp && !waiting {
            view.find.stamp = stamp;
            match count_matches(view, BACKGROUND_BYTES) {
                Counted::Done => {
                    if view.find.at(view.shifted).is_none()
                        && let Some(newest) = view.find.matches.last().copied()
                    {
                        view.show_match(newest);
                    }
                }
                Counted::Later(texts) => self.count_in_background(texts, cx),
            }
        }
        let View::Code(view) = &mut self.view else { return };
        if let Some(ix) = view.find.settle.take()
            && let Some(bounds) = view.list.bounds_for_item(ix)
            && bounds.size.height < view.list.viewport_bounds().size.height / 2.
        {
            reveal_bounds(&view.list, bounds);
        }
        if view.find.reveal > 0 {
            view.find.reveal -= 1;
            if reveal_shown(view, cx) {
                view.find.reveal = 0;
                view.find.settle = view.find.at(view.shifted).map(|at| view.find.matches[at].block);
            }
            cx.notify();
        }
    }

    /// Mark the matches in the answer at block `ix`, drawn now; take them away once find closes or moves on.
    pub(super) fn mark_code_text(&mut self, ix: usize, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        let Some(Some(text)) = view.texts.get(ix).cloned() else {
            return;
        };
        let find = &mut view.find;
        let id = text.entity_id();
        let active = find.active() && find.holds(ix, Part::Answer);
        if !active {
            if find.painted.remove(&id).is_some() {
                text.update(cx, |state, cx| state.clear_range_highlights(cx));
            }
            return;
        }
        let shown = find.shown_in(ix, Part::Answer, view.shifted);
        let rendered = text.read(cx).rendered_text();
        let mut hasher = DefaultHasher::new();
        (find.version, shown, rendered.len()).hash(&mut hasher);
        let key = hasher.finish();
        if find.painted.get(&id).is_some_and(|(_, painted)| *painted == key) {
            return;
        }
        let drawn = find.compiled.ranges(rendered.as_str());
        let current = shown.and_then(|occurrence| place_of(&drawn, occurrence));
        let (plain, strong) = mark_colors();
        let highlights: Vec<RangeHighlight> = drawn
            .into_iter()
            .map(|range| {
                let color = if current.as_ref() == Some(&range) {
                    strong
                } else {
                    plain
                };
                RangeHighlight::new(range, color)
            })
            .collect();
        text.update(cx, |state, cx| {
            if let Err(error) = state.set_range_highlights(highlights, cx) {
                log::debug!("Find could not mark an answer: {error:?}");
            }
        });
        find.painted.insert(id, (text.downgrade(), key));
    }

    /// The bar over the transcript's top right, with the hand-off to the palette under it (`FindBar`).
    pub(super) fn render_code_find_bar(&self, view: &CodeView, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let find = &view.find;
        let searching = find.active() && (view.more || find.counting());
        let label = count_label(&find.query, find.at(view.shifted), find.matches.len(), searching);
        let in_scope: Vec<(Part, usize)> = find
            .counts
            .iter()
            .copied()
            .filter(|(part, _)| find.scope.holds(*part))
            .collect();
        let split = if find.active() {
            breakdown(&in_scope)
        } else {
            String::new()
        };
        // A narrow scope that holds nothing says what the others hold; a click there reads that scope.
        let others = if find.active() && !searching && find.matches.is_empty() && find.scope != Scope::Everywhere {
            other_scopes(&find.counts, find.scope)
        } else {
            Vec::new()
        };
        let elsewhere = (!others.is_empty()).then(|| {
            h_flex()
                .min_w(px(0.))
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(palette.faint)
                .child("No matches here ·")
                .children(others.into_iter().map(|(scope, count)| {
                    div()
                        .id(("find-elsewhere", scope as usize))
                        .flex_none()
                        .text_color(palette.muted)
                        .cursor_pointer()
                        .hover(|style| style.text_color(palette.foreground))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_code_find_scope(scope, cx)))
                        .child(format!("{count} in {}", scope.label()))
                }))
        });
        let scope_open = find.scope_menu;
        let current = find.scope;
        let scope_chip = div()
            .relative()
            .flex_none()
            .child(
                h_flex()
                    .id("find-scope")
                    .h(px(22.))
                    .px(px(6.))
                    .gap(px(4.))
                    .items_center()
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .text_color(palette.muted)
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .child(current.label())
                    .child(glyph(Lucide::ChevronDown, palette.faint).size(px(12.)))
                    .menu_trigger(
                        scope_open,
                        cx,
                        |this: &Workspace| matches!(&this.view, View::Code(view) if view.find.scope_menu),
                        move |this, _, cx| this.set_code_find_scope_menu(!scope_open, cx),
                    ),
            )
            .when(scope_open, |chip| {
                chip.child(deferred(
                    menu_box("find-scope-menu", 220., palette)
                        .absolute()
                        .top(px(26.))
                        .left_0()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.set_code_find_scope_menu(false, cx)))
                        .children(Scope::ALL.into_iter().map(|scope| {
                            menu_row(
                                ("find-scope-row", scope as usize),
                                scope.label().into(),
                                None,
                                scope == current,
                                palette,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.set_code_find_scope(scope, cx)))
                        })),
                ))
            });
        let handoff = h_flex()
            .id("find-handoff")
            .ml_auto()
            .flex_none()
            .px(px(6.))
            .py(px(2.))
            .gap(px(6.))
            .items_center()
            .rounded(px(6.))
            .text_size(px(12.))
            .text_color(palette.faint)
            .cursor_pointer()
            .hover(|style| style.text_color(palette.muted))
            .on_click(cx.listener(|this, _, window, cx| this.search_all_sessions(window, cx)))
            .child(glyph(Lucide::Search, palette.faint).size(px(12.)))
            .child("Search all sessions…")
            .child(div().font_family("Geist Mono").text_size(px(11.)).child(palette_key()));
        // Where the matches are, so a count with most of them in tool output never looks wrong.
        let footer = h_flex()
            .mx(px(6.))
            .mb(px(6.))
            .gap(px(8.))
            .items_center()
            .child(scope_chip)
            .children(elsewhere)
            .when(!split.is_empty(), |row| {
                row.child(
                    div()
                        .min_w(px(0.))
                        .pl(px(6.))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .child(split),
                )
            })
            .child(handoff);
        find_bar(
            Bar {
                input: find.input.as_ref().map(|(input, _)| input.clone()),
                none: !find.query.is_empty() && !searching && find.matches.is_empty(),
                label,
                empty: find.matches.is_empty(),
                step: |this: &mut Workspace, delta, cx| this.code_find_step(delta, cx),
                close: |this, window, cx| this.close_code_find(window, cx),
                footer: Some(footer.into_any_element()),
                options: Some(BarOptions {
                    options: find.options,
                    toggle: |this: &mut Workspace, toggle, cx| this.code_find_toggle(toggle, cx),
                    error: find.error.clone(),
                }),
            },
            palette,
            cx,
        )
        .into_any_element()
    }

    /// The palette, searching for what find has (`openPalette(find.typed)`).
    fn search_all_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let View::Code(view) = &self.view else { return };
        let query = view.find.query.clone();
        self.close_code_find(window, cx);
        self.open_palette_with(&query, window, cx);
    }
}

/// What a pass over the transcript did: counted every part, or left texts to count on the background executor.
enum Counted {
    Done,
    Later(Vec<(CacheKey, String)>),
}

impl Workspace {
    /// Count `texts` with the query as it is now on the background executor, then count the transcript again from the
    /// cache. A result for an older query is dropped.
    fn count_in_background(&mut self, texts: Vec<(CacheKey, String)>, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        let find = &mut view.find;
        let version = find.version;
        let query = find.compiled.clone();
        let count = cx.background_executor().spawn(async move {
            texts
                .into_iter()
                .map(|(key, text)| (key, (text.len(), query.ranges(&text).len())))
                .collect::<Vec<_>>()
        });
        let task = cx.spawn(async move |this, cx| {
            let counted = count.await;
            let landed = this.update(cx, |this, cx| {
                let View::Code(view) = &mut this.view else { return };
                let find = &mut view.find;
                if find.version != version {
                    return;
                }
                find.cache.extend(counted);
                find.counting = None;
                // Counted again at the next frame, from the cache.
                find.stamp = 0;
                cx.notify();
            });
            if let Err(error) = landed {
                log::debug!("Find's count outlived its window: {error}");
            }
        });
        find.counting = Some((version, task));
    }
}

/// Count the matches again, reusing each part's count while its text and the query are as they were.
pub(super) fn update_matches(view: &mut CodeView) {
    count_matches(view, usize::MAX);
}

/// Count the matches again, reusing each part's count while its text and the query are as they were. When the texts not
/// counted before pass `limit` bytes, nothing changes and they are returned to count elsewhere.
fn count_matches(view: &mut CodeView, limit: usize) -> Counted {
    let shifted = view.shifted as isize;
    // In a sub-agent's view, find reads only what shows there.
    let open = &view.open_agents;
    let focus = view.focus.as_deref();
    let mut parts: Vec<(usize, Part, &str, CacheKey)> = Vec::new();
    for (ix, block) in view.blocks.iter().enumerate() {
        let found = match focus {
            Some(focus) => focused_parts(
                block,
                super::code_view::place_in_focus(block, Some(focus), |call| open.get(call).copied().unwrap_or(false)),
            ),
            None => find_parts(block),
        };
        let mut nth: HashMap<Part, u8> = HashMap::new();
        for (part, text) in found {
            let which = nth.entry(part).or_insert(0);
            parts.push((ix, part, text, (ix as isize - shifted, part, *which)));
            *which = which.saturating_add(1);
        }
    }
    let find = &mut view.find;
    let cached = |key: &CacheKey, text: &str| {
        find.cache
            .get(key)
            .filter(|(length, _)| *length == text.len())
            .map(|(_, count)| *count)
    };
    let unread: usize = parts
        .iter()
        .filter(|(_, _, text, key)| cached(key, text).is_none())
        .map(|(_, _, text, _)| text.len())
        .sum();
    if unread > limit {
        let texts = parts
            .iter()
            .filter(|(_, _, text, key)| cached(key, text).is_none())
            .map(|(_, _, text, key)| (*key, text.to_string()))
            .collect();
        return Counted::Later(texts);
    }
    let mut cache = HashMap::new();
    let mut counted = Vec::with_capacity(parts.len());
    for (_, _, text, key) in &parts {
        let count = cached(key, text).unwrap_or_else(|| find.compiled.ranges(text).len());
        cache.insert(*key, (text.len(), count));
        counted.push(count);
    }
    // `matches_by` asks for each part's count once, in order.
    let mut counted = counted.into_iter();
    let all = matches_by(
        parts.iter().map(|(ix, part, text, _)| (*ix, *part, *text)),
        |_, _, _| counted.next().unwrap_or(0),
    );
    find.counts = part_counts(&all);
    let scope = find.scope;
    let matches: Vec<FindMatch> = all.into_iter().filter(|found| scope.holds(found.part)).collect();
    let mut per_block = HashMap::new();
    for found in &matches {
        *per_block.entry((found.block, found.part)).or_insert(0) += 1;
    }
    find.matches = matches;
    find.per_block = per_block;
    find.cache = cache;
    Counted::Done
}

/// Scroll the match shown into view. False while its answer's text view is not made or laid out yet.
fn reveal_shown(view: &mut CodeView, cx: &mut App) -> bool {
    let Some((anchor, part, occurrence)) = view.find.shown else {
        return true;
    };
    let Ok(ix) = usize::try_from(anchor + view.shifted as isize) else {
        return true;
    };
    // A list following its end would snap back to it: it stops there, and follows again once read to the end.
    view.list.pause_following_tail();
    view.list.scroll_to_reveal_item(ix);
    match view.blocks.get(ix).map(Block::inner) {
        Some(Block::Text(_)) if part == Part::Answer => {
            let Some(Some(text)) = view.texts.get(ix) else {
                return false;
            };
            let rendered = text.read(cx).rendered_text();
            if rendered.is_empty() {
                return false;
            }
            let Some(range) = place_of(&view.find.compiled.ranges(rendered.as_str()), occurrence) else {
                // Drawn without the text (a link's address): showing its block shows where it is.
                return true;
            };
            text.update(cx, |state, cx| {
                if let Err(error) = state.reveal_range(range, cx) {
                    log::debug!("Find could not scroll to a match: {error:?}");
                }
            });
            true
        }
        // A block find just opened is laid out at the next frame: scroll again until it is.
        _ => view.list.bounds_for_item(ix).is_some(),
    }
}

/// Ctrl+F, or Cmd+F on macOS.
fn key() -> &'static str {
    if cfg!(target_os = "macos") { "⌘F" } else { "Ctrl+F" }
}

/// The palette's key.
fn palette_key() -> &'static str {
    if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" }
}

#[cfg(test)]
mod tests {
    use super::{
        FindMatch, Part, Scope, breakdown, count_label, find_matches, find_parts, other_scopes, part_counts, place_of,
    };
    use crate::code::{AgentEnd, AgentRow, Block, ToolCall, ToolOutput};

    fn user(seq: i64, text: &str, linked: bool) -> Block {
        let from = linked.then(|| nexus_workbench::event::Sender::Session {
            thread_id: "lead".into(),
            title: "Lead".into(),
        });
        Block::User {
            seq,
            at: 0,
            text: text.into(),
            from,
            rewound: false,
            images: 0,
            image_data: Vec::new(),
        }
    }

    fn found(places: &[(usize, Part, usize)]) -> Vec<FindMatch> {
        places
            .iter()
            .map(|&(block, part, occurrence)| FindMatch {
                block,
                part,
                occurrence,
            })
            .collect()
    }

    fn tool(summary: &str, output: Option<&str>, error: Option<&str>) -> Block {
        Block::Tool {
            call_id: "bash".into(),
            name: "Bash".into(),
            summary: summary.into(),
            error: error.map(Into::into),
            edit: None,
            images: Vec::new(),
            call: Box::new(ToolCall {
                id: "bash".into(),
                input: serde_json::Value::Null,
                output: output.map(|text| ToolOutput {
                    text: text.into(),
                    ..Default::default()
                }),
            }),
        }
    }

    fn agent(prompt: &str) -> Block {
        Block::Agent(Box::new(AgentRow::of(
            "task",
            &serde_json::json!({ "prompt": prompt }),
            None,
        )))
    }

    const NONE: [(Part, &str); 0] = [];

    fn parts(block: &Block) -> Vec<(Part, &str)> {
        find_parts(block).into_vec()
    }

    // `find-logic.test.ts`'s cases, over the transcript's blocks.
    #[test]
    fn finds_every_place_in_your_prompts_and_the_answers_in_any_case_oldest_first() {
        let blocks = vec![
            user(1, "Fix the login test", false),
            Block::Thinking("login".into(), None),
            Block::Text("The LOGIN test failed: login() threw.".into()),
            Block::Error("login".into(), None),
            user(7, "login again", true),
        ];
        assert_eq!(
            find_matches(&blocks, "login", Scope::MessagesAndAnswers),
            found(&[(0, Part::Prompt, 0), (2, Part::Answer, 0), (2, Part::Answer, 1)])
        );
        assert_eq!(
            find_matches(&blocks, "login", Scope::Everywhere),
            found(&[
                (0, Part::Prompt, 0),
                (1, Part::Thinking, 0),
                (2, Part::Answer, 0),
                (2, Part::Answer, 1),
                (3, Part::Error, 0),
            ])
        );
    }

    // One case per `Block` variant: what find reads in it.
    #[test]
    fn a_message_you_sent_is_read_and_a_linked_sessions_is_not() {
        assert_eq!(parts(&user(1, "login", false)), [(Part::Prompt, "login")]);
        assert_eq!(parts(&user(1, "login", true)), NONE);
    }

    #[test]
    fn an_answer_and_a_thought_are_read() {
        assert_eq!(parts(&Block::Text("login".into())), [(Part::Answer, "login")]);
        assert_eq!(
            parts(&Block::Thinking("login".into(), Some(3))),
            [(Part::Thinking, "login")]
        );
    }

    #[test]
    fn a_tool_row_reads_its_summary_and_its_output_or_its_error() {
        assert_eq!(
            parts(&tool("cargo test", Some("1 failed"), None)),
            [(Part::ToolCall, "cargo test"), (Part::ToolOutput, "1 failed")]
        );
        assert_eq!(
            parts(&tool("cargo test", Some("raw"), Some("exit 1"))),
            [(Part::ToolCall, "cargo test"), (Part::ToolOutput, "exit 1")]
        );
        assert_eq!(parts(&tool("cargo test", None, None)), [(Part::ToolCall, "cargo test")]);
    }

    #[test]
    fn an_error_reads_both_its_fields() {
        assert_eq!(
            parts(&Block::Error("failed".into(), Some("stderr".into()))),
            [(Part::Error, "failed"), (Part::Error, "stderr")]
        );
        assert_eq!(parts(&Block::Error("failed".into(), None)), [(Part::Error, "failed")]);
        // Two texts of one kind number their matches on.
        let blocks = vec![Block::Error("login".into(), Some("login".into()))];
        assert_eq!(
            find_matches(&blocks, "login", Scope::Everywhere),
            found(&[(0, Part::Error, 0), (0, Part::Error, 1)])
        );
    }

    #[test]
    fn a_sub_agent_reads_its_task_and_its_steps_read_as_themselves() {
        assert_eq!(parts(&agent("Fix CI")), [(Part::Agent, "Fix CI")]);
        let deep = Block::Inside {
            path: vec!["a".into(), "b".into()],
            block: Box::new(tool("grep", Some("retry_after"), None)),
        };
        assert_eq!(
            parts(&deep),
            [(Part::ToolCall, "grep"), (Part::ToolOutput, "retry_after")]
        );
        let end = Block::AgentEnd(Box::new(AgentEnd {
            call_id: "a".into(),
            running: false,
            empty: false,
            outcome: Some("done".into()),
        }));
        assert_eq!(parts(&end), NONE);
    }

    #[test]
    fn the_rest_of_the_blocks_are_not_read() {
        let blocks = [
            Block::Setup(Box::new(nexus_workbench::setup_timeline::SetupRow::new("setup"))),
            Block::Turn {
                seq: 1,
                at: 0,
                status: nexus_workbench::event::TurnStatus::Completed,
                duration_ms: 0,
                cost_usd: None,
                tokens: 0,
                model: None,
                agent: None,
                reverted: false,
            },
            Block::Omitted,
            Block::Notice("login".into()),
            Block::Page {
                page_id: "pag_1".into(),
                title: Some("login".into()),
                turn: 0,
                seq: 1,
                written: false,
            },
            Block::Approval {
                request_id: "r".into(),
                tool: "Bash".into(),
                summary: "login".into(),
                description: None,
                input: serde_json::Value::Null,
                suggestions: Vec::new(),
                answer: None,
                moved: false,
                message: None,
            },
            Block::Queued {
                seq: 1,
                text: "login".into(),
            },
            Block::Plan(Vec::new()),
        ];
        for block in &blocks {
            assert_eq!(parts(block), NONE, "{block:?}");
        }
    }

    #[test]
    fn a_scope_reads_only_its_parts() {
        let blocks = vec![
            user(1, "token", false),
            Block::Thinking("token".into(), None),
            tool("token", Some("token token"), None),
            agent("token"),
            Block::Text("token".into()),
        ];
        let count = |scope| find_matches(&blocks, "token", scope).len();
        assert_eq!(count(Scope::Everywhere), 7);
        assert_eq!(count(Scope::MessagesAndAnswers), 2);
        assert_eq!(count(Scope::Tools), 4);
        assert_eq!(count(Scope::Thinking), 1);
    }

    #[test]
    fn the_footer_splits_the_count_by_kind() {
        let blocks = vec![
            Block::Text("retry_after retry_after".into()),
            tool("grep retry_after", Some("retry_after"), None),
            Block::Thinking("retry_after".into(), None),
        ];
        let all = find_matches(&blocks, "retry_after", Scope::Everywhere);
        assert_eq!(
            breakdown(&part_counts(&all)),
            "2 answers · 1 thinking · 1 tool call · 1 tool output"
        );
        assert_eq!(breakdown(&[(Part::Answer, 1), (Part::Error, 0)]), "1 answer");
        assert_eq!(breakdown(&[]), "");
    }

    #[test]
    fn reads_the_text_as_typed() {
        let blocks = vec![
            user(1, "Fix the login test", false),
            Block::Text("The LOGIN test failed: login() threw.".into()),
        ];
        let find = |query| find_matches(&blocks, query, Scope::Everywhere);
        assert!(find("t").len() > 3);
        assert_eq!(find("login()"), found(&[(1, Part::Answer, 0)]));
        assert_eq!(find(" test").len(), 2);
        assert_eq!(find(""), Vec::new());
    }

    #[test]
    fn the_count_says_which_match_of_how_many_none_or_that_it_is_still_reading() {
        assert_eq!(count_label("login", Some(2), 12, false), "3 of 12");
        assert_eq!(count_label("login", None, 0, false), "No matches");
        // While the older pages are read, the matches found so far: they can be stepped through already.
        assert_eq!(count_label("login", Some(0), 3, true), "Searching… 3");
        assert_eq!(count_label("login", None, 0, true), "Searching…");
        assert_eq!(count_label("", None, 0, false), "");
    }

    #[test]
    fn the_field_takes_esc_the_arrows_and_alt_c_w_r() {
        use super::{FieldKey, field_key};
        use crate::workspace::find_bar::Toggle;
        use gpui_kit::Keystroke;
        let key = |stroke: &'static str| field_key(&Keystroke::parse(stroke).expect(stroke));
        assert_eq!(key("escape"), Some(FieldKey::Close));
        assert_eq!(key("up"), Some(FieldKey::Step(-1)));
        assert_eq!(key("down"), Some(FieldKey::Step(1)));
        assert_eq!(key("alt-c"), Some(FieldKey::Toggle(Toggle::Case)));
        assert_eq!(key("alt-w"), Some(FieldKey::Toggle(Toggle::Word)));
        assert_eq!(key("alt-r"), Some(FieldKey::Toggle(Toggle::Regex)));
        // Anything else goes on to the session or the field: typing, Shift+Esc, Ctrl+Alt+C, Alt+Shift+R.
        for stroke in [
            "c",
            "r",
            "shift-escape",
            "ctrl-up",
            "ctrl-alt-c",
            "alt-shift-r",
            "cmd-alt-w",
            "alt-x",
        ] {
            assert_eq!(key(stroke), None, "{stroke}");
        }
    }

    #[test]
    fn closing_leaves_open_what_find_opened_for_the_match_shown() {
        use super::CodeFind;
        use crate::workspace::find_reveal::Opening;
        let mut find = CodeFind {
            open: true,
            scope_menu: true,
            opened: vec![Opening::Thought(4)],
            ..CodeFind::default()
        };
        assert!(find.close().is_empty());
        assert!(!find.open && !find.scope_menu);
        // Forgotten, not undone: the next step or find does not close it under the person.
        assert!(find.opened.is_empty());
    }

    #[test]
    fn a_scope_with_no_match_says_what_the_others_hold() {
        let counts = [(Part::Answer, 2), (Part::ToolOutput, 9), (Part::Error, 1)];
        assert_eq!(
            other_scopes(&counts, Scope::Thinking),
            [
                (Scope::Everywhere, 12),
                (Scope::MessagesAndAnswers, 2),
                (Scope::Tools, 9)
            ]
        );
        // An error is read only Everywhere.
        assert_eq!(
            other_scopes(&[(Part::Error, 1)], Scope::Tools),
            [(Scope::Everywhere, 1)]
        );
        assert!(other_scopes(&[], Scope::Tools).is_empty());
        assert_eq!(
            Scope::ALL.map(Scope::label),
            ["Everywhere", "Messages and answers", "Tools", "Thinking"]
        );
    }

    #[test]
    fn an_answer_drawing_fewer_matches_marks_its_last_one_drawn() {
        let drawn = vec![0..5, 10..15];
        assert_eq!(place_of(&drawn, 0), Some(0..5));
        assert_eq!(place_of(&drawn, 1), Some(10..15));
        assert_eq!(place_of(&drawn, 4), Some(10..15));
        assert_eq!(place_of(&[], 0), None);
    }
}
