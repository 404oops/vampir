//! Things that float above the view: tooltips and a command palette, and
//! the search field with results that the palette is built from.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, AnyView, App, Context, Div, Entity, FontWeight, InteractiveElement, KeyDownEvent,
    MouseButton, MouseDownEvent, Point, Render, Rgba, ScrollHandle, SharedString, StyledText,
    Window, deferred, div, point, prelude::*, px,
};

use crate::controls::{WidgetContext, search_field};
use crate::easing::{ease_out_cubic, progress};
use crate::keyboard::{self, Dismiss, Key, Orientation};
use crate::lighting;
use crate::palette::Palette;
use crate::state::{
    COMBO_REVEAL, ComboId, ControlHost, ControlState, ListChange, MOVE, SWITCH_SLIDE, Tag,
};
use crate::text_input::{self as text, TextInput};

// ---- Tooltip ----------------------------------------------------------------

/// A tooltip's content: one line, optionally with an accelerator after it.
///
/// GPUI already owns the hard part, which is deciding when a tooltip should
/// appear and where it fits. This is only what it looks like, handed to
/// `.tooltip(..)` on any interactive element.
pub struct Tooltip {
    text: SharedString,
    shortcut: Option<SharedString>,
    palette: Palette,
}

/// What a tooltip says: a label, and optionally the shortcut after it.
///
/// A plain `&str` converts into one, so a control that takes a `Hint` can
/// be handed `"Undo"`; `Hint::new("Favourite").shortcut(display("secondary-d"))`
/// adds the accelerator. Purely a label: binding the key is the host's
/// business.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub text: SharedString,
    pub shortcut: Option<SharedString>,
}

impl Hint {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            shortcut: None,
        }
    }

    /// The accelerator shown after the label.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Builds the callback `.tooltip(..)` wants.
    pub fn tooltip(self, palette: Palette) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        move |_window, cx| {
            let hint = self.clone();
            cx.new(move |_cx| Tooltip {
                text: hint.text,
                shortcut: hint.shortcut,
                palette,
            })
            .into()
        }
    }
}

impl From<&str> for Hint {
    fn from(text: &str) -> Self {
        Hint::new(SharedString::from(text))
    }
}

impl From<String> for Hint {
    fn from(text: String) -> Self {
        Hint::new(text)
    }
}

impl From<SharedString> for Hint {
    fn from(text: SharedString) -> Self {
        Hint::new(text)
    }
}

impl Tooltip {
    /// Builds the callback `.tooltip(..)` wants, for any interactive element
    /// of the host's own. GPUI allows one tooltip per element.
    ///
    /// ```ignore
    /// div().id("thumbnail").child(image).tooltip(Tooltip::text("Open", palette))
    /// ```
    pub fn text(
        text: impl Into<SharedString>,
        palette: Palette,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        Hint::new(text).tooltip(palette)
    }

    /// The same, with an accelerator shown after the label.
    pub fn with_shortcut(
        text: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
        palette: Palette,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        Hint::new(text).shortcut(shortcut).tooltip(palette)
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let dark = palette.is_dark;
        let fill = if dark {
            palette.soft_fill
        } else {
            palette.field_surface
        };
        div()
            .px(px(8.0))
            .py(px(4.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(px(5.0))
            .bg(fill)
            .border_1()
            .border_color(lighting::rim(fill, dark))
            .shadow(lighting::panel(dark))
            .text_size(px(11.5))
            .text_color(palette.text_primary)
            .whitespace_nowrap()
            .child(self.text.clone())
            .children(
                self.shortcut
                    .clone()
                    .map(|shortcut| div().text_color(palette.text_secondary).child(shortcut)),
            )
    }
}

// ---- Command palette --------------------------------------------------------

/// One entry in a [`command_palette`].
#[derive(Clone, Debug)]
pub struct Command {
    /// Comes back to the activation callback. Unique within one list: it
    /// names the row's element and the record its motion is kept under.
    pub id: SharedString,
    pub label: SharedString,
    /// Where the command lives, shown quietly before the label.
    pub group: Option<SharedString>,
    pub shortcut: Option<SharedString>,
}

impl Command {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            group: None,
            shortcut: None,
        }
    }

    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }
}

/// One result from a host-ranked search. Its position is already its rank:
/// [`ranked_search_list`] and [`ranked_command_palette`] never filter or
/// sort it, and [`rank_results`] is there for a host that wants the
/// toolkit's fuzzy ranking rather than its own.
///
/// The host may replace the slice at any time, as each source finishes
/// loading. Ids must be unique within one list and stable across updates.
/// Until the person moves the highlight it stays on the first row, so a
/// better match arriving takes it. Once they have moved it, it stays on the
/// result they moved it to, found by its id, so a source that lands after
/// they have arrowed down never leaves Enter on whatever now fills that
/// row. A new query puts it back on the first row either way.
#[derive(Clone, Debug)]
pub struct SearchResult {
    pub id: SharedString,
    pub label: SharedString,
    /// A second, quieter line under the label.
    pub detail: Option<SharedString>,
    /// Shown once before each run of results from the same source.
    pub section: Option<SharedString>,
    pub shortcut: Option<SharedString>,
    leading: Option<Leading>,
    /// A [`Command`]'s group, which a [`command_list`] shows before the
    /// label rather than as a heading: commands are ranked across groups,
    /// so one group's commands seldom arrive in a run.
    group: Option<SharedString>,
}

/// The host's drawing for a result's leading slot, in a type of its own so
/// that [`SearchResult`] can still be `Debug`.
#[derive(Clone)]
struct Leading(Rc<dyn Fn(Palette) -> AnyElement>);

impl std::fmt::Debug for Leading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Leading(..)")
    }
}

impl SearchResult {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
            section: None,
            shortcut: None,
            leading: None,
            group: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn section(mut self, section: impl Into<SharedString>) -> Self {
        self.section = Some(section.into());
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// A palette-aware visual in the fixed leading slot, such as an icon or
    /// favicon. The host supplies its own drawing; the toolkit sizes and
    /// aligns the slot across the list.
    pub fn leading<E: IntoElement + 'static>(
        mut self,
        render: impl Fn(Palette) -> E + 'static,
    ) -> Self {
        self.leading = Some(Leading(Rc::new(move |palette| {
            render(palette).into_any_element()
        })));
        self
    }
}

/// A command as a result row, so commands and results share one drawing.
fn command_result(command: &Command) -> SearchResult {
    SearchResult {
        id: command.id.clone(),
        label: command.label.clone(),
        detail: None,
        section: None,
        shortcut: command.shortcut.clone(),
        leading: None,
        group: command.group.clone(),
    }
}

/// How well a query matches a candidate, or `None` if it does not.
///
/// Each word of the query is matched in order. A contiguous run is taken
/// ahead of a scattered one, the same run the row highlights, so a filename
/// extension is the match the score saw and the one drawn. The score
/// rewards a run that starts a word — after whitespace, `-`, `_`, `.` or
/// `/` — and a run that continues from the previous character. The
/// candidate's length is then subtracted, so "Open" outranks "Opened"
/// without a word-start bonus having to do it.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let query = FoldedQuery::new(query);
    if query.is_empty() {
        return Some(0);
    }
    query.score(&Folded::new(candidate))
}

/// One case fold for scoring and highlighting. A scalar that lowercases to
/// several characters (`ß` → `ss`, `İ` → `i` + dot) occupies several folded
/// positions and one source range, so the two paths cannot disagree about
/// whether it matched.
#[derive(Clone, Copy)]
struct FoldedChar {
    ch: char,
    source_start: usize,
    source_end: usize,
    /// Previous source character is a word boundary, or this is the start.
    starts_word: bool,
    /// Previous source character is not alphanumeric, or this is the start.
    /// Detail lines use this broader boundary.
    detail_word: bool,
}

#[derive(Default)]
struct Folded {
    chars: Vec<FoldedChar>,
    /// Source characters, not folded ones: the length penalty counts what
    /// the person reads.
    source_chars: i32,
}

impl Folded {
    fn new(text: &str) -> Self {
        let mut folded = Self::default();
        folded.refold(text);
        folded
    }

    /// Replaces the contents with `text`, keeping the allocation, so one
    /// buffer serves every candidate in a list.
    fn refold(&mut self, text: &str) {
        self.chars.clear();
        self.source_chars = 0;
        let mut buf = [0u8; 4];
        let mut previous = None;
        for (start, ch) in text.char_indices() {
            self.source_chars += 1;
            let end = start + ch.len_utf8();
            let starts_word = previous.is_none_or(is_word_boundary);
            let detail_word = previous.is_none_or(|previous: char| !previous.is_alphanumeric());
            previous = Some(ch);
            if ch.is_ascii() {
                self.chars.push(FoldedChar {
                    ch: ch.to_ascii_lowercase(),
                    source_start: start,
                    source_end: end,
                    starts_word,
                    detail_word,
                });
                continue;
            }
            let encoded = ch.encode_utf8(&mut buf);
            let mut first = true;
            for folded in encoded.to_lowercase().chars() {
                self.chars.push(FoldedChar {
                    ch: folded,
                    source_start: start,
                    source_end: end,
                    starts_word: first && starts_word,
                    detail_word: first && detail_word,
                });
                first = false;
            }
        }
    }
}

fn is_word_boundary(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '-' | '_' | '.' | '/')
}

/// A query's words, folded once for however many candidates it is scored
/// against.
struct FoldedQuery {
    words: Vec<Folded>,
}

impl FoldedQuery {
    fn new(query: &str) -> Self {
        Self {
            words: query.split_whitespace().map(Folded::new).collect(),
        }
    }

    /// Only whitespace, which matches everything with no ranking.
    fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Match score before the length penalty. `None` when a word is absent.
    fn raw_match(&self, hay: &Folded) -> Option<i32> {
        if self.is_empty() {
            return None;
        }
        let mut cursor = 0;
        let mut score = 0i32;
        for needle in &self.words {
            let (next, word_score) = place_word(needle, hay, cursor)?;
            cursor = next;
            score += word_score;
        }
        Some(score)
    }

    fn score(&self, hay: &Folded) -> Option<i32> {
        self.raw_match(hay).map(|score| score - hay.source_chars)
    }
}

fn place_word(needle: &Folded, hay: &Folded, from: usize) -> Option<(usize, i32)> {
    let n = needle.chars.len();
    if n == 0 {
        return Some((from, 0));
    }
    let chars = &hay.chars;
    if chars.len().saturating_sub(from) >= n
        && let Some(start) = (from..=chars.len() - n).find(|&start| {
            needle
                .chars
                .iter()
                .zip(&chars[start..start + n])
                .all(|(wanted, have)| wanted.ch == have.ch)
        })
    {
        return Some((start + n, run_score(&chars[start..start + n])));
    }
    let mut last = None;
    let mut score = 0i32;
    let mut cursor = from;
    for wanted in &needle.chars {
        let offset = chars[cursor..]
            .iter()
            .position(|have| have.ch == wanted.ch)?;
        let index = cursor + offset;
        let have = &chars[index];
        score += if have.starts_word { 12 } else { 2 };
        if index > 0 && last == Some(index - 1) {
            score += 6;
        }
        last = Some(index);
        cursor = index + 1;
    }
    Some((cursor, score))
}

fn run_score(run: &[FoldedChar]) -> i32 {
    let mut score = if run[0].starts_word { 12 } else { 2 };
    for have in &run[1..] {
        score += if have.starts_word { 12 } else { 2 };
        score += 6;
    }
    score
}

/// Label score when the label contains the query, otherwise the same match
/// against `group + label` with the penalty still taken from the label.
/// A group qualifies a command; its length does not push the command down.
///
/// `label` and `grouped` are scratch buffers reused across a whole list.
fn command_score(
    query: &FoldedQuery,
    command: &Command,
    label: &mut Folded,
    grouped: &mut Folded,
) -> Option<i32> {
    label.refold(&command.label);
    if let Some(score) = query.score(label) {
        return Some(score);
    }
    let group = command.group.as_deref()?;
    grouped.refold(group);
    // The group and the label are separate words. Without a boundary here
    // a query could run from the end of one into the start of the other.
    grouped.chars.push(FoldedChar {
        ch: ' ',
        source_start: 0,
        source_end: 0,
        starts_word: false,
        detail_word: false,
    });
    grouped.chars.extend_from_slice(&label.chars);
    query
        .raw_match(grouped)
        .map(|score| score - label.source_chars)
}

/// Commands matching a query, best first. Ties keep their original order,
/// so a host's own ranking survives where the score cannot separate two.
pub fn fuzzy_filter(query: &str, commands: &[Command]) -> Vec<Command> {
    matching_commands(query, commands)
        .map(Clone::clone)
        .collect()
}

// Keep filtering borrowed until the caller chooses its final representation:
// the command bar needs SearchResults, not an intermediate owned command list.
fn matching_commands<'a>(
    query: &str,
    commands: &'a [Command],
) -> impl Iterator<Item = &'a Command> {
    let query = FoldedQuery::new(query);
    let empty = query.is_empty();
    let mut scored: Vec<(i32, usize, &Command)> = if empty {
        Vec::new()
    } else {
        let (mut label, mut grouped) = (Folded::default(), Folded::default());
        commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| {
                command_score(&query, command, &mut label, &mut grouped)
                    .map(|score| (score, index, command))
            })
            .collect()
    };
    // The original index makes this ordering total while preserving ties.
    scored.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let original = if empty { commands } else { &[] };
    original
        .iter()
        .chain(scored.into_iter().map(|(_, _, command)| command))
}

pub(crate) fn command_results(query: &str, commands: &[Command]) -> Vec<SearchResult> {
    matching_commands(query, commands)
        .map(command_result)
        .collect()
}

/// One list's filtered rows, kept while the list stays rendered and until
/// its query or its commands change.
pub(crate) struct CommandRowCache {
    id: &'static str,
    query: SharedString,
    fingerprint: u64,
    touched: u32,
    rows: Rc<[SearchResult]>,
}

impl CommandRowCache {
    pub(crate) fn is_recent(&self, frame: u32) -> bool {
        frame.wrapping_sub(self.touched) <= 1
    }
}

fn command_fingerprint(commands: &[Command]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    commands.len().hash(&mut hasher);
    for command in commands {
        command.id.hash(&mut hasher);
        command.label.hash(&mut hasher);
        command.group.hash(&mut hasher);
        command.shortcut.hash(&mut hasher);
    }
    hasher.finish()
}

/// Rows for `id`, reused while the query and the commands are the ones
/// already scored. A palette reveal repaints for 140ms; scoring again on
/// each of those frames does not change the list.
pub(crate) fn cached_command_results(
    state: &ControlState,
    id: &'static str,
    query: &SharedString,
    commands: &[Command],
) -> Rc<[SearchResult]> {
    let frame = state.current_frame();
    let fingerprint = command_fingerprint(commands);
    let mut cache = state.command_rows.borrow_mut();
    if let Some(index) = cache.iter().position(|entry| entry.id == id) {
        let entry = &mut cache[index];
        entry.touched = frame;
        if entry.query == *query && entry.fingerprint == fingerprint {
            return entry.rows.clone();
        }
        let rows: Rc<[SearchResult]> = command_results(query, commands).into();
        entry.query = query.clone();
        entry.fingerprint = fingerprint;
        entry.rows = rows.clone();
        return rows;
    }
    let rows: Rc<[SearchResult]> = command_results(query, commands).into();
    cache.push(CommandRowCache {
        id,
        query: query.clone(),
        fingerprint,
        touched: frame,
        rows: rows.clone(),
    });
    rows
}

/// A short search list draws every row. Past this many, the list scrolls
/// and only the window around the scroll is built.
fn search_list_windows(count: usize) -> bool {
    let pitch = COMMAND_ROW_HEIGHT + ROW_GAP;
    count as f32 * pitch > INLINE_RESULT_MAX_HEIGHT + ROW_GAP
}

/// Results matching a query, best first within each section, for a host
/// that would rather rank with [`fuzzy_score`] than with its own measure
/// before handing them to [`ranked_search_list`] or
/// [`ranked_command_palette`].
///
/// Each section appears once, its results together under one heading, and
/// sections are ordered by their best result: ranking across every source
/// at once would scatter them into a heading per row. The label, the detail
/// and the section are all searched, so "book" finds everything under
/// Bookmarks. Ties keep the order the sources were assembled in, and an
/// empty query keeps source order within each section and puts sections in
/// their first-seen order.
pub fn rank_results(query: &str, results: &[SearchResult]) -> Vec<SearchResult> {
    let query = FoldedQuery::new(query);
    let empty = query.is_empty();
    // Scored on the label alone: it is what the person reads and
    // abbreviates, and the score's length penalty would otherwise let a
    // long detail line push a result down. A result that matches only
    // through its detail or section still qualifies, after every result
    // whose label matched, in the order it came.
    let mut searchable = String::new();
    let mut folded = Folded::default();
    let mut rank = |result: &SearchResult| -> Option<Option<i32>> {
        folded.refold(&result.label);
        if let Some(score) = query.score(&folded) {
            return Some(Some(score));
        }
        if result.detail.is_none() && result.section.is_none() {
            return None;
        }
        let capacity = result.label.len()
            + [&result.detail, &result.section]
                .into_iter()
                .flatten()
                .map(|part| part.len() + 1)
                .sum::<usize>();
        searchable.clear();
        searchable.reserve(capacity);
        searchable.push_str(&result.label);
        for part in [&result.detail, &result.section].into_iter().flatten() {
            searchable.push(' ');
            searchable.push_str(part);
        }
        folded.refold(&searchable);
        query.raw_match(&folded).map(|_| None)
    };
    type Run<'a> = Vec<(Option<i32>, &'a SearchResult)>;
    let mut sections: Vec<(Option<&str>, Run)> = Vec::new();
    let mut positions: HashMap<Option<&str>, usize> = HashMap::new();
    for result in results {
        let Some(rank) = (if empty { Some(Some(0)) } else { rank(result) }) else {
            continue;
        };
        let section = result.section.as_deref();
        let index = *positions.entry(section).or_insert_with(|| {
            let index = sections.len();
            sections.push((section, Vec::new()));
            index
        });
        sections[index].1.push((rank, result));
    }
    // Empty queries already have source order. Stable sorts keep that order
    // for ties when a nonempty query actually needs ranking.
    if !empty {
        for (_, run) in &mut sections {
            run.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        }
        sections.sort_by_key(|(_, run)| std::cmp::Reverse(run[0].0));
    }
    sections
        .into_iter()
        .flat_map(|(_, run)| run)
        .map(|(_, result)| result.clone())
        .collect()
}

/// Which line of a row is being emphasised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Label,
    Detail,
}

/// Byte ranges to emphasise in displayed text, for each word of the query.
///
/// In a label, a contiguous run of the word anywhere reads best, and
/// failing one the letters of a fuzzy abbreviation are marked wherever they
/// fall: the label is what the person was abbreviating. A detail line is
/// not, so there only a contiguous run that starts a word counts — "in"
/// picks out "in" but not the middle of "morning", and scattered letters
/// that happen to come in the right order are not a match at all.
fn matched_ranges(text: &str, query: &str, line: Line) -> Vec<Range<usize>> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let hay = Folded::new(text);
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for word in query.split_whitespace() {
        let needle = Folded::new(word);
        let n = needle.chars.len();
        if n == 0 {
            continue;
        }
        let whole = (hay.chars.len() >= n).then(|| {
            (0..=hay.chars.len() - n).find(|&start| {
                needle
                    .chars
                    .iter()
                    .zip(&hay.chars[start..start + n])
                    .all(|(wanted, have)| wanted.ch == have.ch)
                    && (line == Line::Label || hay.chars[start].detail_word)
            })
        });
        if let Some(start) = whole.flatten() {
            ranges.push(hay.chars[start].source_start..hay.chars[start + n - 1].source_end);
        } else if line == Line::Label {
            // A failed abbreviation must not leave its matched prefix highlighted.
            let checkpoint = ranges.len();
            let mut from = 0;
            for wanted in &needle.chars {
                let Some(offset) = hay.chars[from..]
                    .iter()
                    .position(|have| have.ch == wanted.ch)
                else {
                    ranges.truncate(checkpoint);
                    break;
                };
                let index = from + offset;
                ranges.push(hay.chars[index].source_start..hay.chars[index].source_end);
                from = index + 1;
            }
        }
    }
    ranges.sort_unstable_by_key(|range| range.start);
    let mut merged = 0;
    for index in 0..ranges.len() {
        let range = ranges[index].clone();
        if merged > 0 && range.start <= ranges[merged - 1].end {
            ranges[merged - 1].end = ranges[merged - 1].end.max(range.end);
        } else {
            ranges[merged] = range;
            merged += 1;
        }
    }
    ranges.truncate(merged);
    ranges
}

fn emphasised(text: &SharedString, query: &str, line: Line) -> StyledText {
    StyledText::new(text.clone()).with_highlights(
        matched_ranges(text, query, line)
            .into_iter()
            .map(|range| (range, FontWeight::SEMIBOLD.into())),
    )
}

/// Height of one row in a [`command_list`], and of any result row without
/// a detail line.
pub const COMMAND_ROW_HEIGHT: f32 = 30.0;
/// Height of a result row with a detail line under its label.
const DETAIL_ROW_HEIGHT: f32 = 44.0;
const SECTION_HEIGHT: f32 = 20.0;
const ROW_GAP: f32 = 1.0;
const ROW_INSET: f32 = 9.0;
const LEADING_SIZE: f32 = 20.0;
const ROW_SPACING: f32 = 8.0;
/// The tallest an inline result list grows before it scrolls.
const INLINE_RESULT_MAX_HEIGHT: f32 = 300.0;
/// The same for the list in a palette, which has the window to itself.
pub(crate) const PALETTE_RESULT_MAX_HEIGHT: f32 = 340.0;

struct RowPlacement {
    /// Whether a section heading goes above this row.
    heading: bool,
    /// Which run of this section the heading belongs to.
    heading_run: usize,
    top: f32,
    height: f32,
}

/// Where each result sits in its list. Worked out from the row metrics
/// rather than read back from the last layout, so a highlight that moved
/// with its result can be scrolled to in the same frame the results
/// changed, before anything has been laid out.
fn row_layout(results: &[SearchResult]) -> Vec<RowPlacement> {
    let mut previous: Option<&str> = None;
    let mut runs: HashMap<&str, usize> = HashMap::new();
    let mut top = 0.0;
    results
        .iter()
        .map(|result| {
            let section = result.section.as_deref();
            let heading_section = section.filter(|_| section != previous);
            previous = section;
            let (heading, heading_run) = if let Some(section) = heading_section {
                let count = runs.entry(section).or_default();
                let run = *count;
                *count += 1;
                (true, run)
            } else {
                (false, 0)
            };
            if heading {
                top += SECTION_HEIGHT + ROW_GAP;
            }
            let height = if result.detail.is_some() {
                DETAIL_ROW_HEIGHT
            } else {
                COMMAND_ROW_HEIGHT
            };
            let placement = RowPlacement {
                heading,
                heading_run,
                top,
                height,
            };
            top += height + ROW_GAP;
            placement
        })
        .collect()
}

/// How far a row or heading has arrived. A list that has just appeared
/// arrives whole, with whatever brought it. Once it is up, rows the query
/// lets through fade in at their place and rows that stay slide to their
/// new one, so typing reads as the list being sifted rather than replaced.
fn arrival(state: &ControlState, key: Tag, fresh: bool) -> f32 {
    if fresh {
        state.tween(key, 1.0, SWITCH_SLIDE)
    } else {
        state.tween_from(key, 0.0, 1.0, SWITCH_SLIDE)
    }
}

/// The rows of a result list in the order given. Section names are quiet
/// headings rather than rows; only results take a keyboard step.
fn result_rows<V: ControlHost>(
    id: &'static str,
    results: &[SearchResult],
    highlighted: usize,
    ctx: WidgetContext<'_, '_, '_, V>,
    on_activate: &Activate<V>,
) -> Vec<AnyElement> {
    let placements = row_layout(results);
    build_result_rows(
        VisibleRows {
            id,
            emphasis: "",
            results,
            placements: &placements,
            visible: 0..results.len(),
            highlighted,
            positioned: false,
        },
        ctx,
        on_activate,
    )
}

/// Keep one viewport of spare rows on either side, so a wheel step or a
/// short place tween never exposes an unbuilt edge. The scroll container's
/// full height is kept separately from these visible children.
fn visible_result_range(placements: &[RowPlacement], offset: f32, viewport: f32) -> Range<usize> {
    let viewport = viewport.max(1.0);
    let scroll_top = (-offset).max(0.0);
    let start = scroll_top - viewport - SECTION_HEIGHT;
    let end = scroll_top + 2.0 * viewport + SECTION_HEIGHT;
    placements.partition_point(|row| row.top + row.height < start)
        ..placements.partition_point(|row| row.top <= end)
}

struct VisibleRows<'a> {
    id: &'static str,
    emphasis: &'a str,
    results: &'a [SearchResult],
    placements: &'a [RowPlacement],
    visible: Range<usize>,
    highlighted: usize,
    positioned: bool,
}

fn build_result_rows<V: ControlHost>(
    slice: VisibleRows<'_>,
    ctx: WidgetContext<'_, '_, '_, V>,
    on_activate: &Activate<V>,
) -> Vec<AnyElement> {
    let VisibleRows {
        id,
        emphasis,
        results,
        placements,
        visible,
        highlighted,
        positioned,
    } = slice;
    let WidgetContext { palette, view, cx } = ctx;
    let state = view.control_state();
    let fresh = !state.present(id);
    let has_leading = results.iter().any(|result| result.leading.is_some());
    let place = |top: f32, child: AnyElement| -> AnyElement {
        if positioned {
            div()
                .absolute()
                .top(px(top))
                .left_0()
                .right_0()
                .child(child)
                .into_any_element()
        } else {
            child
        }
    };
    let mut elements = Vec::with_capacity(if positioned {
        2 * visible.len()
    } else {
        visible.len()
    });
    for index in visible {
        let (result, placement) = (&results[index], &placements[index]);
        if placement.heading
            && let Some(section) = &result.section
        {
            // Keyed by the section, and by which of its runs this is should
            // a host split one, rather than by the result under it: whichever
            // result leads the run, it is the same heading, and it fades in
            // once and slides with the rows.
            let key = |part: &'static str| Tag::new((id, part, section, placement.heading_run));
            let shown = arrival(state, key("section-shown"), fresh);
            let top = placement.top - SECTION_HEIGHT - ROW_GAP;
            let offset = state.tween(key("section-place"), top, MOVE) - top;
            elements.push(place(
                top,
                section_heading(section, has_leading, shown, offset, palette),
            ));
        }
        let look = RowLook {
            active: index == highlighted,
            has_leading,
            fresh,
            palette,
        };
        elements.push(place(
            placement.top,
            result_row(
                id,
                result,
                emphasis,
                placement,
                look,
                WidgetContext { palette, view, cx },
                on_activate.clone(),
            ),
        ));
    }
    elements
}

fn section_heading(
    section: &SharedString,
    has_leading: bool,
    shown: f32,
    offset: f32,
    palette: Palette,
) -> AnyElement {
    // Over the labels rather than the icons, so a heading reads as the
    // title of the run of results under it.
    let inset = if has_leading {
        ROW_INSET + LEADING_SIZE + ROW_SPACING
    } else {
        ROW_INSET
    };
    div()
        .relative()
        .top(px(offset))
        .h(px(SECTION_HEIGHT))
        .flex_none()
        .px(px(inset))
        .flex()
        .items_center()
        .opacity(shown)
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.text_secondary)
        .child(section.clone())
        .into_any_element()
}

#[derive(Clone, Copy)]
struct RowLook {
    active: bool,
    has_leading: bool,
    fresh: bool,
    palette: Palette,
}

/// One row of a result list or a command list: the same chrome for both,
/// so a command palette and a results palette cannot drift apart.
fn result_row<V: ControlHost>(
    id: &'static str,
    result: &SearchResult,
    emphasis: &str,
    placement: &RowPlacement,
    look: RowLook,
    ctx: WidgetContext<'_, '_, '_, V>,
    on_activate: Activate<V>,
) -> AnyElement {
    let WidgetContext { view, cx, .. } = ctx;
    let state = view.control_state();
    let RowLook {
        active,
        has_leading,
        fresh,
        palette,
    } = look;
    let key = |part: &'static str| Tag::new((id, part, &result.id));
    // Keyed by the result rather than the row, so the highlight and the
    // fade belong to the result as it moves.
    let on = state.blend(key("lit"), active, SWITCH_SLIDE);
    // Secondary ink is for unselected rows; all selected text needs
    // the foreground paired with the accent surface underneath it.
    let secondary = crate::color::lerp(palette.text_secondary, palette.soft_label, on);
    let shown = arrival(state, key("shown"), fresh);
    let offset = state.tween(key("place"), placement.top, MOVE) - placement.top;
    let picked = result.id.clone();
    div()
        .id(Tag::new((id, "result", &result.id)).element_id())
        .relative()
        .top(px(offset))
        .opacity(shown)
        .h(px(placement.height))
        .flex_none()
        .w_full()
        .px(px(ROW_INSET))
        .flex()
        .items_center()
        .gap(px(ROW_SPACING))
        .rounded(px(5.0))
        .cursor_pointer()
        .text_size(px(12.5))
        .text_color(crate::color::lerp(
            palette.text_primary,
            palette.soft_label,
            on,
        ))
        .when(on > 0.01, |el| {
            el.bg(lighting::lit_at(palette.soft_fill, 0.08, on))
        })
        .when(!active, |el| {
            el.hover(move |style| style.bg(palette.row_hover))
        })
        .on_click(cx.listener(move |this, _event, window, cx| {
            on_activate(this, picked.clone(), window, cx);
            cx.notify();
        }))
        .when(has_leading, |el| {
            el.child(
                div()
                    .size(px(LEADING_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(result.leading.as_ref().map(|leading| (leading.0)(palette))),
            )
        })
        .children(
            result
                .group
                .clone()
                .map(|group| div().flex_none().text_color(secondary).child(group)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .truncate()
                        .child(emphasised(&result.label, emphasis, Line::Label)),
                )
                .children(result.detail.as_ref().map(|detail| {
                    div()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(secondary)
                        .child(emphasised(detail, emphasis, Line::Detail))
                })),
        )
        .children(result.shortcut.clone().map(|shortcut| {
            div()
                .flex_none()
                .text_size(px(11.5))
                .text_color(secondary)
                .child(shortcut)
        }))
        .into_any_element()
}

/// A list of matching commands, one row each, with one highlighted.
///
/// The rows on their own, for a host that filters and moves the highlight
/// itself; [`search_list`] is these under a search field with the keys
/// wired, and [`command_palette`] is that in an overlay. Each row reports
/// its `Command::id` when clicked.
pub fn command_list<V: ControlHost>(
    id: &'static str,
    matches: &[Command],
    highlighted: usize,
    ctx: WidgetContext<'_, '_, '_, V>,
    on_activate: impl Fn(&mut V, SharedString, &mut Window, &mut Context<V>) + 'static,
) -> Div {
    // A concrete `Div` rather than `impl IntoElement`: in the 2024 edition an
    // opaque return captures every input lifetime, which would keep `cx`
    // borrowed for as long as the list lived and stop the caller building
    // anything else with it.
    let results: Vec<SearchResult> = matches.iter().map(command_result).collect();
    let on_activate: Activate<V> = Rc::new(on_activate);
    let rows = result_rows(id, &results, highlighted, ctx, &on_activate);
    // Clipped, so a row sliding up from where it was emerges from the list's
    // edge instead of crossing whatever sits below it.
    div()
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .overflow_hidden()
        .children(rows)
}

/// What a palette panel does on Escape.
pub(crate) type Dismissed<V> = Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

pub(crate) type Activate<V> = Rc<dyn Fn(&mut V, SharedString, &mut Window, &mut Context<V>)>;

/// A search field with the rows that match it underneath, and the keys
/// between the two: Up and Down move the highlight, Enter picks it.
///
/// The host owns the query input and the items; this filters the items by
/// the query with [`fuzzy_filter`], keeps the keyboard's row in
/// [`ControlState`] under `id`, and reports the picked
/// `Command::id` — from a click and from Enter alike. The keys arrive as the
/// field's own actions: a single-line field has no use for Up, Down or an
/// Enter it has nothing to submit to, so it passes them on, and they are
/// caught here on the element that holds the field — which is also why they
/// only work while the field has the keyboard.
pub fn search_list<V: ControlHost>(
    id: &'static str,
    query: &Entity<TextInput>,
    items: &[Command],
    mut ctx: WidgetContext<'_, '_, '_, V>,
    window: &Window,
    on_activate: impl Fn(&mut V, SharedString, &mut Window, &mut Context<V>) + 'static,
) -> Div {
    let palette = ctx.palette;
    let on_activate: Activate<V> = Rc::new(on_activate);
    let text = query.read(ctx.cx).shared_text();
    let matches = cached_command_results(ctx.view.control_state(), id, &text, items);
    if search_list_windows(matches.len()) {
        return scrolling_search_list(
            ScrollingSearch {
                id,
                query,
                text: &text,
                emphasis: "",
                results: &matches,
                empty_message: "No matching commands",
                fades: (Palette::transparent(), Palette::transparent()),
            },
            ctx,
            window,
            on_activate,
        );
    }
    let ids: Rc<[SharedString]> = matches.iter().map(|result| result.id.clone()).collect();
    let (highlighted, _) = ctx.view.control_state().follow_list(id, &text, &ids);
    let on_rows = on_activate.clone();
    let rows = result_rows(id, &matches, highlighted, ctx.reborrow(), &on_rows);
    let cx: &mut Context<V> = &mut *ctx.cx;
    let list = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(search_field(id, query, palette, window, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .overflow_hidden()
                .children(rows),
        );
    list_keys(list, id, ids, None, cx, on_activate)
}

/// A search field over results the host has already filtered and ranked,
/// in a list that scrolls under the field once it is taller than a few
/// rows. The keys work as in [`search_list`], except that Page Up and Page
/// Down move a viewport at a time; section headings take no keyboard step,
/// and the highlighted row is kept in view.
///
/// The host may replace `results` at any time. A new query puts the
/// highlight back on the first result and the list back at its top. Results
/// that change under the same query leave an untouched highlight on the
/// first row, and keep one the person has moved on the result they moved it
/// to, by id, scrolling to keep it in view — see [`SearchResult`].
///
/// `start` and `end` are the colours of the surface under the list's top
/// and bottom edges, which its edge fades land on, as for
/// [`scroll_fades`](crate::scroll_fades); the list's viewport is
/// [`ControlState::scroll`](crate::ControlState::scroll)`((id, "list"))`,
/// whose bounds say where those edges are. `id` identifies the list in
/// [`ControlState`], as for [`search_list`].
#[allow(clippy::too_many_arguments)]
pub fn ranked_search_list<V: ControlHost>(
    id: &'static str,
    query: &Entity<TextInput>,
    results: &[SearchResult],
    start: Rgba,
    end: Rgba,
    ctx: WidgetContext<'_, '_, '_, V>,
    window: &Window,
    on_activate: impl Fn(&mut V, SharedString, &mut Window, &mut Context<V>) + 'static,
) -> Div {
    let text = query.read(ctx.cx).shared_text();
    scrolling_search_list(
        ScrollingSearch {
            id,
            query,
            text: &text,
            emphasis: &text,
            results,
            empty_message: "No results",
            fades: (start, end),
        },
        ctx,
        window,
        Rc::new(on_activate),
    )
}

struct ScrollingSearch<'a> {
    id: &'static str,
    query: &'a Entity<TextInput>,
    text: &'a str,
    emphasis: &'a str,
    results: &'a [SearchResult],
    empty_message: &'static str,
    fades: (Rgba, Rgba),
}

fn scrolling_search_list<V: ControlHost>(
    spec: ScrollingSearch<'_>,
    mut ctx: WidgetContext<'_, '_, '_, V>,
    window: &Window,
    on_activate: Activate<V>,
) -> Div {
    let palette = ctx.palette;
    let list = result_list(
        spec.id,
        spec.text,
        spec.emphasis,
        spec.results,
        INLINE_RESULT_MAX_HEIGHT,
        ctx.reborrow(),
        on_activate.clone(),
    );
    let state = ctx.view.control_state();
    let cx: &mut Context<V> = &mut *ctx.cx;
    let element = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(search_field(spec.id, spec.query, palette, window, cx))
        .child(result_viewport(
            spec.id,
            list.elements,
            &list.navigation,
            spec.empty_message,
            spec.fades,
            palette,
            state,
        ));
    list_keys(
        element,
        spec.id,
        list.ids,
        Some(list.navigation),
        cx,
        on_activate,
    )
}

/// A scrolling result list's rows, with what its keys need to move through
/// them.
pub(crate) struct ResultList {
    elements: Vec<AnyElement>,
    ids: Rc<[SharedString]>,
    navigation: Rc<ResultNavigation>,
}

/// Draws a scrolling result list, keeping the keyboard's row on its result
/// as the results change and the list's scroll in step with the row.
pub(crate) fn result_list<V: ControlHost>(
    id: &'static str,
    query: &str,
    emphasis: &str,
    results: &[SearchResult],
    max_height: f32,
    ctx: WidgetContext<'_, '_, '_, V>,
    on_activate: Activate<V>,
) -> ResultList {
    let ids: Rc<[SharedString]> = results.iter().map(|result| result.id.clone()).collect();
    let state = ctx.view.control_state();
    let (highlighted, change) = state.follow_list(id, query, &ids);
    let scroll = state.scroll((id, "list"));
    let placements = row_layout(results);
    let rows = placements
        .iter()
        .map(|placement| placement.top..placement.top + placement.height)
        .collect();
    let navigation = Rc::new(ResultNavigation {
        scroll,
        rows,
        max_height,
    });
    match change {
        ListChange::Reset => navigation.scroll.set_offset(Point::default()),
        ListChange::Moved => navigation.reveal(highlighted),
        ListChange::Same => {}
    }
    let painted_height = f32::from(navigation.scroll.bounds().size.height);
    let viewport = if painted_height > 0.0 {
        painted_height
    } else {
        max_height
    };
    let visible = visible_result_range(
        &placements,
        f32::from(navigation.scroll.offset().y),
        viewport,
    );
    let elements = build_result_rows(
        VisibleRows {
            id,
            emphasis,
            results,
            placements: &placements,
            visible,
            highlighted,
            positioned: true,
        },
        ctx,
        &on_activate,
    );
    ResultList {
        elements,
        ids,
        navigation,
    }
}

/// A result list's rows in a viewport that scrolls under the query field,
/// which stays where it is.
fn result_viewport(
    id: &'static str,
    rows: Vec<AnyElement>,
    navigation: &ResultNavigation,
    empty_message: &'static str,
    (start, end): (Rgba, Rgba),
    palette: Palette,
    state: &ControlState,
) -> Div {
    let empty = navigation.rows.is_empty();
    div()
        .relative()
        .child(
            crate::scroll::contain_scroll(
                div()
                    .id(Tag::new((id, "list")).element_id())
                    .max_h(px(navigation.max_height))
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .restrict_scroll_to_axis(),
                &navigation.scroll,
                crate::scroll::ScrollAxis::Vertical,
            )
            .child(
                div()
                    .relative()
                    // A flex child otherwise shrinks to the viewport,
                    // leaving the scroll handle with no distance to move.
                    .flex_none()
                    .w_full()
                    .h(px(navigation.content_height()))
                    .children(rows),
            )
            .when(empty, |el| {
                el.child(
                    div()
                        .h(px(COMMAND_ROW_HEIGHT))
                        .px(px(ROW_INSET))
                        .flex()
                        .items_center()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(palette.text_secondary)
                        .child(empty_message),
                )
            }),
        )
        // A long list fades at the edge that has more past it, rather than
        // slicing a row in half.
        .children(crate::scroll::scroll_fades(
            state,
            id,
            &navigation.scroll,
            crate::scroll::ScrollAxis::Vertical,
            start,
            end,
        ))
}

/// Where a scrolling list's results are, for the keys that move through it.
struct ResultNavigation {
    scroll: ScrollHandle,
    /// Each result's extent, top to bottom, in the list's own coordinates.
    rows: Vec<Range<f32>>,
    max_height: f32,
}

impl ResultNavigation {
    fn content_height(&self) -> f32 {
        self.rows.last().map_or(0.0, |row| row.end)
    }

    fn viewport_height(&self) -> f32 {
        self.content_height().min(self.max_height)
    }

    /// Scrolls just far enough to bring result `index` clear of the edge
    /// fades.
    fn reveal(&self, index: usize) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let viewport = self.viewport_height();
        let offset = self.scroll.offset();
        let next = revealed_offset(
            f32::from(offset.y),
            self.content_height() - viewport,
            0.0..viewport,
            row.clone(),
        );
        self.scroll.set_offset(point(offset.x, px(next)));
    }
}

/// The result a page away from `current`: the first whose top is a whole
/// viewport past it, or the end of the list.
fn page_target(key: Key, current: usize, rows: &[Range<f32>], viewport: f32) -> Option<usize> {
    let last = rows.len().checked_sub(1)?;
    let current = current.min(last);
    let page = viewport.max(1.0);
    match key {
        Key::PageDown => {
            let threshold = rows[current].start + page;
            Some(
                ((current + 1)..=last)
                    .find(|&index| rows[index].start >= threshold)
                    .unwrap_or(last),
            )
        }
        Key::PageUp => {
            let threshold = rows[current].start - page;
            Some(
                (0..current)
                    .rev()
                    .find(|&index| rows[index].start <= threshold)
                    .unwrap_or(0),
            )
        }
        _ => None,
    }
}

/// The scroll offset that shows `item` inside `viewport`, short of the
/// edge fades, moving as little as it can.
fn revealed_offset(offset: f32, max_offset: f32, viewport: Range<f32>, item: Range<f32>) -> f32 {
    let margin = crate::scroll::SCROLL_FADE.min((viewport.end - viewport.start) / 4.0);
    let wanted = if item.start + offset < viewport.start + margin {
        viewport.start + margin - item.start
    } else if item.end + offset > viewport.end - margin {
        viewport.end - margin - item.end
    } else {
        offset
    };
    wanted.clamp(-max_offset.max(0.0), 0.0)
}

fn navigate_list<V: ControlHost>(
    this: &mut V,
    id: &'static str,
    ids: &[SharedString],
    key: Key,
    navigation: Option<&ResultNavigation>,
    cx: &mut Context<V>,
) {
    let count = ids.len();
    let state = this.control_state();
    let here = state.list_position(id).min(count.saturating_sub(1));
    let moved = match (key, navigation) {
        (Key::PageUp | Key::PageDown, Some(navigation)) => {
            page_target(key, here, &navigation.rows, navigation.viewport_height())
        }
        // A list that does not scroll has no page to measure, so Page moves
        // ten, as it does on a slider.
        (Key::PageUp, None) => count.checked_sub(1).map(|_| here.saturating_sub(10)),
        (Key::PageDown, None) => count.checked_sub(1).map(|last| (here + 10).min(last)),
        _ => keyboard::step(key, Orientation::Vertical, here, count),
    };
    if let Some(moved) = moved
        && let Some(picked) = ids.get(moved)
    {
        state.highlight_list_item(id, moved, picked);
        if let Some(navigation) = navigation {
            navigation.reveal(moved);
        }
        cx.notify();
    }
}

/// Puts a filtering list's keys on the element that holds its query field:
/// Up and Down move the highlight through `ids`, Page Up and Page Down move
/// it a page, Enter picks the highlighted one.
fn list_keys<V: ControlHost, E: InteractiveElement>(
    element: E,
    id: &'static str,
    ids: Rc<[SharedString]>,
    navigation: Option<Rc<ResultNavigation>>,
    cx: &mut Context<V>,
    on_activate: Activate<V>,
) -> E {
    let step = {
        let ids = ids.clone();
        Rc::new(move |this: &mut V, key: Key, cx: &mut Context<V>| {
            navigate_list(this, id, &ids, key, navigation.as_deref(), cx);
        })
    };
    let step_down = step.clone();
    let step_page = step.clone();
    element
        .on_action(cx.listener(move |this, _: &text::Up, _window, cx| {
            step(this, Key::Up, cx);
        }))
        .on_action(cx.listener(move |this, _: &text::Down, _window, cx| {
            step_down(this, Key::Down, cx);
        }))
        // The field has no actions for Page Up and Page Down, so they
        // arrive as keys.
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _window, cx| {
            if let Some(key @ (Key::PageUp | Key::PageDown)) = keyboard::key(event) {
                cx.stop_propagation();
                step_page(this, key, cx);
            }
        }))
        .on_action(cx.listener(move |this, _: &text::Enter, window, cx| {
            let here = this
                .control_state()
                .list_position(id)
                .min(ids.len().saturating_sub(1));
            if let Some(picked) = ids.get(here) {
                on_activate(this, picked.clone(), window, cx);
                cx.notify();
            }
        }))
}

/// When palette `id` opened, if it is the one open.
pub(crate) fn palette_opened_at(state: &ControlState, id: ComboId) -> Option<Instant> {
    state
        .palette_overlay
        .as_ref()
        .filter(|open| open.id == id)
        .map(|open| open.opened_at)
}

/// The host's callback, run after the palette closes, which hands the
/// keyboard back where it was, so a command that opens something starts
/// from the right place.
fn closing_palette<V: ControlHost>(
    on_activate: impl Fn(&mut V, SharedString, &mut Window, &mut Context<V>) + 'static,
) -> Activate<V> {
    Rc::new(move |view: &mut V, picked, window, cx| {
        view.control_state_mut().close_palette(window, cx);
        on_activate(view, picked, window, cx);
    })
}

/// Centred overlay with a filter field and a list of matching commands.
///
/// Open it with [`ControlState::open_palette`](crate::ControlState::open_palette)
/// — or [`toggle_palette`](crate::ControlState::toggle_palette), from
/// whatever shortcut the host gives it; while `id` is not open this returns
/// nothing. The host owns the query input and the commands. The palette
/// filters them with [`fuzzy_filter`], moves the highlight with Up, Down,
/// Page Up and Page Down, keeping it in view, runs the highlighted command
/// on Enter or a clicked one, and closes on Escape or a press on the scrim.
/// It closes before a command runs, handing the keyboard back where it was,
/// so a command that opens something starts from the right place.
pub fn command_palette<V: ControlHost>(
    id: ComboId,
    query: &Entity<TextInput>,
    commands: &[Command],
    mut ctx: WidgetContext<'_, '_, '_, V>,
    window: &Window,
    on_activate: impl Fn(&mut V, SharedString, &mut Window, &mut Context<V>) + 'static,
) -> Option<impl IntoElement> {
    let opened_at = palette_opened_at(ctx.view.control_state(), id)?;
    let text = query.read(ctx.cx).shared_text();
    let matches = cached_command_results(ctx.view.control_state(), id, &text, commands);
    let on_activate = closing_palette(on_activate);
    let list = result_list(
        id,
        &text,
        "",
        &matches,
        PALETTE_RESULT_MAX_HEIGHT,
        ctx.reborrow(),
        on_activate.clone(),
    );
    Some(palette_with_results(
        PaletteContent {
            id,
            query,
            list,
            empty_message: "No matching commands",
        },
        opened_at,
        ctx,
        window,
        on_activate,
    ))
}

/// An overlay for results the host has already filtered and ranked: a
/// [`command_palette`] in every way that concerns opening, the keyboard and
/// closing, whose rows are [`SearchResult`]s, kept on their result as the
/// results change, exactly as in [`ranked_search_list`].
pub fn ranked_command_palette<V: ControlHost>(
    id: ComboId,
    query: &Entity<TextInput>,
    results: &[SearchResult],
    mut ctx: WidgetContext<'_, '_, '_, V>,
    window: &Window,
    on_activate: impl Fn(&mut V, SharedString, &mut Window, &mut Context<V>) + 'static,
) -> Option<impl IntoElement> {
    let opened_at = palette_opened_at(ctx.view.control_state(), id)?;
    let text = query.read(ctx.cx).shared_text();
    let on_activate = closing_palette(on_activate);
    let list = result_list(
        id,
        &text,
        &text,
        results,
        PALETTE_RESULT_MAX_HEIGHT,
        ctx.reborrow(),
        on_activate.clone(),
    );
    Some(palette_with_results(
        PaletteContent {
            id,
            query,
            list,
            empty_message: "No results",
        },
        opened_at,
        ctx,
        window,
        on_activate,
    ))
}

pub(crate) struct PaletteContent<'a> {
    pub(crate) id: ComboId,
    pub(crate) query: &'a Entity<TextInput>,
    pub(crate) list: ResultList,
    pub(crate) empty_message: &'static str,
}

/// The palette shell and its keyboard contract are shared by fuzzy commands
/// and host-ranked results, so they cannot drift on Escape, scrim or focus.
fn palette_with_results<V: ControlHost>(
    content: PaletteContent<'_>,
    opened_at: Instant,
    ctx: WidgetContext<'_, '_, '_, V>,
    window: &Window,
    on_activate: Activate<V>,
) -> impl IntoElement {
    let id = content.id;
    let WidgetContext { palette, view, cx } = ctx;
    // The panel arrives the way a menu does: the same reveal, a short drift
    // down into place.
    let reveal = ease_out_cubic(progress(
        opened_at,
        view.control_state().scaled(COMBO_REVEAL),
    ));
    let panel = palette_panel(
        content,
        WidgetContext { palette, view, cx },
        window,
        on_activate,
        Rc::new(|this: &mut V, window: &mut Window, cx: &mut Context<V>| {
            this.control_state_mut().close_palette(window, cx);
        }),
    )
    // A little above centre: the list grows downward, and a palette pinned
    // to the middle ends up low on the screen as soon as it has results.
    .mt(gpui::relative(0.16))
    .relative()
    .top(px(-6.0 * (1.0 - reveal)))
    .opacity(reveal)
    .w(px(PALETTE_WIDTH))
    .max_w(gpui::relative(0.9))
    .rounded(px(10.0))
    .border_1()
    .border_color(lighting::rim(palette_fill(palette), palette.is_dark))
    .shadow(lighting::panel(palette.is_dark));
    deferred(
        div()
            .id(Tag::new((id, "scrim")).element_id())
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .bg(crate::color::with_alpha(
                palette.scrim(),
                palette.scrim().alpha * reveal,
            ))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event: &MouseDownEvent, window, cx| {
                    this.control_state_mut().close_palette(window, cx);
                    cx.notify();
                }),
            )
            .child(panel),
    )
    .priority(180)
}

/// How wide a command palette is, in a window or over one.
pub(crate) const PALETTE_WIDTH: f32 = 520.0;
/// The padding and gap around and between the palette's query field and
/// its list, which a window sized to the palette has to add up.
pub(crate) const PALETTE_PADDING: f32 = 8.0;
const PALETTE_GAP: f32 = 6.0;

/// The palette's surface: the field colour in the light scheme, where the
/// panel lifts off the page by its shadow, and the soft fill in the dark one.
pub(crate) fn palette_fill(palette: Palette) -> Rgba {
    if palette.is_dark {
        palette.soft_fill
    } else {
        palette.field_surface
    }
}

/// The height of a palette panel holding `list`, padding included: what a
/// window sized to the panel needs.
#[cfg(feature = "command-bar-window")]
pub(crate) fn palette_panel_height(list: &ResultList) -> f32 {
    let rows = if list.navigation.rows.is_empty() {
        COMMAND_ROW_HEIGHT
    } else {
        list.navigation.viewport_height()
    };
    2.0 * PALETTE_PADDING + crate::controls::CONTROL_HEIGHT + PALETTE_GAP + rows
}

/// The panel every command palette is made of: the query field over the
/// result list, with the list's keys, and Escape answered by `on_dismiss`.
/// The overlay places it over a scrim; the command bar window fills itself
/// with it. One implementation, so the two cannot drift on keys, focus or
/// results.
pub(crate) fn palette_panel<V: ControlHost>(
    content: PaletteContent<'_>,
    ctx: WidgetContext<'_, '_, '_, V>,
    window: &Window,
    on_activate: Activate<V>,
    on_dismiss: Dismissed<V>,
) -> Div {
    let PaletteContent {
        id,
        query,
        list,
        empty_message,
    } = content;
    let WidgetContext { palette, view, cx } = ctx;
    let state = view.control_state();
    let fill = palette_fill(palette);
    let panel = div()
        .flex()
        .flex_col()
        .gap(px(PALETTE_GAP))
        .p(px(PALETTE_PADDING))
        .bg(fill)
        .occlude()
        // Once `bind_keys` has run, Escape arrives as this action and never
        // as a key. The query field has the keyboard, and this is the first
        // thing above it.
        .on_action(cx.listener(move |this, _: &Dismiss, window, cx| {
            on_dismiss(this, window, cx);
            cx.notify();
        }))
        .child(search_field(id, query, palette, window, cx))
        .child(result_viewport(
            id,
            list.elements,
            &list.navigation,
            empty_message,
            (fill, fill),
            palette,
            state,
        ));
    list_keys(panel, id, list.ids, Some(list.navigation), cx, on_activate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shorter_word_outranks_the_same_run_with_a_tail() {
        let open = fuzzy_score("open", "Open").expect("matches");
        let opened = fuzzy_score("open", "Opened").expect("matches");
        assert!(open > opened, "Open ({open}) should beat Opened ({opened})");
    }

    #[test]
    fn an_extension_outranks_the_same_letters_later_in_a_longer_name() {
        let file = fuzzy_score("pdf", "report.pdf").expect("matches");
        let export = fuzzy_score("pdf", "Export as PDF").expect("matches");
        assert!(
            file > export,
            "report.pdf ({file}) should beat Export as PDF ({export})"
        );
        assert_eq!(
            matched_ranges("report.pdf", "pdf", Line::Label),
            vec![7..10]
        );
    }

    #[test]
    fn command_rows_are_reused_until_the_query_or_a_label_changes() {
        let state = ControlState::new();
        let query = SharedString::from("pdf");
        let commands = vec![
            Command::new("report", "report.pdf"),
            Command::new("export", "Export as PDF"),
        ];
        let first = cached_command_results(&state, "files", &query, &commands);
        let again = cached_command_results(&state, "files", &query, &commands);
        assert!(Rc::ptr_eq(&first, &again));
        let mut renamed = commands;
        renamed[0].label = "report-v2.pdf".into();
        let changed = cached_command_results(&state, "files", &query, &renamed);
        assert!(!Rc::ptr_eq(&first, &changed));
    }

    #[test]
    fn a_short_search_list_stays_inline() {
        assert!(!search_list_windows(8));
        assert!(search_list_windows(11));
    }

    #[test]
    fn word_starts_outrank_scattered_letters() {
        let open_file = fuzzy_score("opf", "Open File").expect("matches");
        let scattered = fuzzy_score("opf", "Optional Prefix").expect("matches");
        assert!(
            open_file > scattered,
            "expected Open File ({open_file}) above Optional Prefix ({scattered})"
        );
    }

    #[test]
    fn a_query_that_is_not_a_subsequence_does_not_match() {
        assert!(fuzzy_score("zzz", "Open File").is_none());
        assert!(fuzzy_score("elif", "Open File").is_none());
    }

    #[test]
    fn an_empty_query_keeps_everything_in_its_original_order() {
        let commands = vec![
            Command::new("b", "Much longer first command"),
            Command::new("a", "First"),
        ];
        for query in ["", " \t\n"] {
            let filtered = fuzzy_filter(query, &commands);
            let ids: Vec<&str> = filtered.iter().map(|command| command.id.as_ref()).collect();
            assert_eq!(ids, vec!["b", "a"]);
        }
    }

    #[test]
    fn consecutive_unicode_characters_get_the_same_bonus_as_ascii() {
        assert_eq!(fuzzy_score("été", "été"), fuzzy_score("ete", "ete"));
        assert_eq!(fuzzy_score("b", "a\tb"), fuzzy_score("b", "a b"));
    }

    #[test]
    fn the_group_is_searched_along_with_the_label() {
        let commands = vec![Command::new("save", "Save").group("File")];
        assert_eq!(fuzzy_filter("file sa", &commands).len(), 1);
    }

    #[test]
    fn emphasis_prefers_a_whole_match_and_merges_overlapping_words() {
        assert_eq!(
            matched_ranges("Design system", "sign des", Line::Label),
            vec![0..6]
        );
        assert_eq!(
            matched_ranges("Open File", "opf", Line::Label),
            vec![0..2, 5..6]
        );
    }

    #[test]
    fn emphasis_uses_valid_unicode_byte_boundaries() {
        assert_eq!(
            matched_ranges("Café résumé", "fé su", Line::Label),
            vec![2..5, 9..11]
        );
        assert!(matched_ranges("Café", "", Line::Label).is_empty());
    }

    /// A detail line is not what the person abbreviated, so scattered
    /// letters there are coincidence, and so is a run inside a word.
    #[test]
    fn a_detail_line_emphasises_only_runs_that_start_a_word() {
        let detail = "Project board · 2 minutes ago";
        assert!(matched_ranges(detail, "de", Line::Detail).is_empty());
        assert_eq!(matched_ranges(detail, "boa", Line::Detail), vec![8..11]);
        assert!(matched_ranges("Visited this morning", "in", Line::Detail).is_empty());
        assert_eq!(
            matched_ranges("Visited this morning", "mor", Line::Detail),
            vec![13..16]
        );
        assert_eq!(
            matched_ranges("Design review", "de", Line::Label),
            vec![0..2]
        );
        assert_eq!(matched_ranges("Morning", "in", Line::Label), vec![4..6]);
    }

    /// The gallery's sources, in the order it assembles them.
    fn sources() -> Vec<SearchResult> {
        [
            (
                "tab-design",
                "Design review",
                "Project board · 2 minutes ago",
                "Open tabs",
            ),
            (
                "tab-release",
                "Release checklist",
                "Draft · Current window",
                "Open tabs",
            ),
            (
                "tab-insights",
                "Traffic insights",
                "Analytics · Current window",
                "Open tabs",
            ),
            ("tab-issues", "Issue tracker", "42 open tasks", "Open tabs"),
            (
                "bookmark-system",
                "Design system",
                "Components and colour recipes",
                "Bookmarks",
            ),
            (
                "bookmark-keys",
                "Keyboard shortcuts",
                "Reference · Documentation",
                "Bookmarks",
            ),
            (
                "bookmark-api",
                "API reference",
                "Framework documentation",
                "Bookmarks",
            ),
            (
                "bookmark-roadmap",
                "Project roadmap",
                "Milestones and plans",
                "Bookmarks",
            ),
            (
                "file-budget",
                "Quarterly budget",
                "Shared documents · Updated today",
                "Files",
            ),
            (
                "file-summary",
                "Meeting summary",
                "Notes · Updated yesterday",
                "Files",
            ),
            (
                "history-notes",
                "Design notes",
                "Visited this morning",
                "History",
            ),
            (
                "history-changelog",
                "Release notes",
                "Visited yesterday",
                "History",
            ),
            (
                "action-invite",
                "Invite teammate",
                "Share this workspace",
                "Actions",
            ),
            (
                "action-export",
                "Export report",
                "Save a local copy",
                "Actions",
            ),
        ]
        .into_iter()
        .map(|(id, label, detail, section)| {
            SearchResult::new(id, label).detail(detail).section(section)
        })
        .collect()
    }

    #[test]
    fn ranking_keeps_each_section_together() {
        let sources = sources();
        for query in ["", "de", "re", "design", "no", "book"] {
            let ranked = rank_results(query, &sources);
            let mut seen: Vec<&str> = Vec::new();
            for result in &ranked {
                let section = result
                    .section
                    .as_deref()
                    .expect("every source has a section");
                if seen.last() != Some(&section) {
                    assert!(
                        !seen.contains(&section),
                        "{section} heads two runs for {query:?}"
                    );
                    seen.push(section);
                }
            }
        }
        let ids = |query: &str| -> Vec<SharedString> {
            rank_results(query, &sources)
                .into_iter()
                .map(|result| result.id)
                .collect()
        };
        let all: Vec<SharedString> = sources.iter().map(|result| result.id.clone()).collect();
        assert_eq!(ids(""), all);
        // "Design notes" is a character shorter than the other two labels,
        // so History leads. The other two tie and keep source order.
        assert_eq!(
            ids("design"),
            ["history-notes", "tab-design", "bookmark-system"]
        );
        // Through the section alone, in source order.
        assert_eq!(
            ids("book"),
            [
                "bookmark-system",
                "bookmark-keys",
                "bookmark-api",
                "bookmark-roadmap"
            ]
        );
        assert!(ids("zzz").is_empty());
    }

    #[test]
    fn many_distinct_sections_keep_source_order() {
        let results: Vec<_> = (0..2_000)
            .map(|index| {
                SearchResult::new(format!("item-{index}"), "Entry")
                    .section(format!("Section {index}"))
            })
            .collect();
        let ranked = rank_results("", &results);
        assert_eq!(ranked.len(), results.len());
        assert!(ranked.iter().zip(&results).all(|(a, b)| a.id == b.id));
    }

    #[test]
    fn ranking_scores_the_label_not_the_length_of_the_detail() {
        let results = [
            SearchResult::new("long", "Design review")
                .detail("A detail line long enough to cost several points of length"),
            SearchResult::new("short", "Design notes").detail("Brief"),
            SearchResult::new("detail-only", "Weekly sync").detail("Design"),
        ];
        let ranked: Vec<SharedString> = rank_results("design", &results)
            .into_iter()
            .map(|result| result.id)
            .collect();
        // The long detail does not count. The shorter label does, and a
        // detail-only match stays after every label match.
        assert_eq!(ranked, ["short", "long", "detail-only"]);
    }

    #[test]
    fn section_headings_take_room_but_no_keyboard_step() {
        let results = [
            SearchResult::new("a", "First")
                .section("Tabs")
                .detail("Detail"),
            SearchResult::new("b", "Second").section("Tabs"),
            SearchResult::new("c", "Third"),
            SearchResult::new("d", "Fourth")
                .section("Bookmarks")
                .detail("Detail"),
        ];
        let layout = row_layout(&results);
        assert_eq!(
            layout.iter().map(|row| row.heading).collect::<Vec<_>>(),
            [true, false, false, true]
        );
        assert_eq!(
            layout.iter().map(|row| row.top).collect::<Vec<_>>(),
            [21.0, 66.0, 97.0, 149.0]
        );
        assert_eq!(
            layout.iter().map(|row| row.height).collect::<Vec<_>>(),
            [
                DETAIL_ROW_HEIGHT,
                COMMAND_ROW_HEIGHT,
                COMMAND_ROW_HEIGHT,
                DETAIL_ROW_HEIGHT
            ]
        );
    }

    #[test]
    fn a_long_result_list_builds_only_the_window_around_its_scroll() {
        let results: Vec<_> = (0..10_000)
            .map(|index| SearchResult::new(format!("item-{index}"), "Entry"))
            .collect();
        let layout = row_layout(&results);
        let target = 5_000;
        let visible = visible_result_range(&layout, -layout[target].top, 300.0);
        assert!(visible.contains(&target));
        assert!(visible.len() < 40, "offscreen rows must stay unbuilt");
        assert_eq!(visible_result_range(&layout, 0.0, 300.0).start, 0);
    }

    #[test]
    fn page_navigation_moves_by_viewport_and_stops_at_edges() {
        let rows: Vec<Range<f32>> = [21.0, 66.0, 99.0, 153.0, 198.0, 243.0]
            .into_iter()
            .map(|top| top..top + 30.0)
            .collect();
        assert_eq!(page_target(Key::PageDown, 0, &rows, 100.0), Some(3));
        assert_eq!(page_target(Key::PageUp, 3, &rows, 100.0), Some(0));
        assert_eq!(page_target(Key::PageDown, 3, &rows, 100.0), Some(5));
        assert_eq!(page_target(Key::PageUp, 0, &rows, 100.0), Some(0));
        assert_eq!(page_target(Key::PageDown, 0, &[], 100.0), None);
    }

    #[test]
    fn highlighted_result_clears_scroll_edge_fades() {
        assert_eq!(revealed_offset(0.0, 300.0, 0.0..100.0, 90.0..110.0), -35.0);
        assert_eq!(
            revealed_offset(-130.0, 300.0, 0.0..100.0, 120.0..140.0),
            -95.0
        );
        assert_eq!(revealed_offset(0.0, 300.0, 0.0..100.0, 0.0..20.0), 0.0);
        assert_eq!(
            revealed_offset(-295.0, 300.0, 0.0..100.0, 380.0..400.0),
            -300.0
        );
    }

    #[test]
    fn long_inline_results_page_to_a_row_inside_their_own_viewport() {
        let results: Vec<_> = (0..14)
            .map(|index| {
                SearchResult::new(format!("result-{index}"), format!("Result {index}"))
                    .section(if index < 7 { "Tabs" } else { "Files" })
                    .detail("A second line")
            })
            .collect();
        let navigation = ResultNavigation {
            scroll: ScrollHandle::new(),
            rows: row_layout(&results)
                .iter()
                .map(|row| row.top..row.top + row.height)
                .collect(),
            max_height: INLINE_RESULT_MAX_HEIGHT,
        };
        let viewport = navigation.viewport_height();
        assert_eq!(viewport, INLINE_RESULT_MAX_HEIGHT);
        let target = page_target(Key::PageDown, 0, &navigation.rows, viewport)
            .expect("page down reaches a result");
        let row = navigation.rows[target].clone();
        assert!(row.start >= viewport);
        let offset = revealed_offset(
            0.0,
            navigation.content_height() - viewport,
            0.0..viewport,
            row.clone(),
        );
        assert!(offset < 0.0);
        assert!(row.end + offset <= viewport - crate::scroll::SCROLL_FADE);
    }

    /// A list shorter than its cap is all viewport, so nothing scrolls and
    /// a page goes to the end.
    #[test]
    fn a_short_list_is_its_own_viewport() {
        let results: Vec<_> = (0..3)
            .map(|index| SearchResult::new(format!("r{index}"), "Result"))
            .collect();
        let navigation = ResultNavigation {
            scroll: ScrollHandle::new(),
            rows: row_layout(&results)
                .iter()
                .map(|row| row.top..row.top + row.height)
                .collect(),
            max_height: PALETTE_RESULT_MAX_HEIGHT,
        };
        assert_eq!(navigation.content_height(), 3.0 * COMMAND_ROW_HEIGHT + 2.0);
        assert_eq!(navigation.viewport_height(), navigation.content_height());
        assert_eq!(
            page_target(
                Key::PageDown,
                0,
                &navigation.rows,
                navigation.viewport_height()
            ),
            Some(2)
        );
    }

    #[test]
    fn command_row_cache_reuses_while_drawn_and_retires_once_closed() {
        let state = ControlState::new();
        let commands = vec![Command::new("open", "Open File")];
        let query = SharedString::from("open");
        let first = cached_command_results(&state, "palette", &query, &commands);
        assert!(Rc::ptr_eq(
            &first,
            &cached_command_results(&state, "palette", &query, &commands)
        ));
        state.animating();
        assert_eq!(state.command_rows.borrow().len(), 1);
        state.animating();
        assert_eq!(state.command_rows.borrow().len(), 1);
        state.animating();
        assert!(state.command_rows.borrow().is_empty());
    }
}

#[cfg(test)]
#[path = "emphasis_bench.rs"]
mod emphasis_bench;

#[cfg(test)]
#[path = "search_bench.rs"]
mod search_bench;
