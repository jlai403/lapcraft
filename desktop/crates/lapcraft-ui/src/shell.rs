use std::{ops::Range, rc::Rc};

use gpui::{
    Action, App, AppContext as _, Bounds, ClipboardItem, Context, CursorStyle, Div, Element,
    ElementId, ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable,
    GlobalElementId, KeyBinding, KeyBindingContextPredicate, LayoutId, PaintQuad, Pixels, Point,
    QuitMode, Render, ShapedLine, SharedString, Style, Subscription, TextRun, TitlebarOptions,
    UTF16Selection, UnderlineStyle, Window, WindowBounds, WindowOptions, actions, div, fill, hsla,
    point, prelude::*, px, relative, rgb, rgba, size,
};

const COLOR_BACKGROUND: u32 = 0x0b1020;
const COLOR_SIDEBAR: u32 = 0x0f172a;
const COLOR_SURFACE: u32 = 0x111827;
const COLOR_BORDER: u32 = 0x1f2937;
const COLOR_TEXT: u32 = 0xe5e7eb;
const COLOR_MUTED: u32 = 0x94a3b8;
const COLOR_ACCENT: u32 = 0x60a5fa;
const COLOR_ACTIVE: u32 = 0x1e3a8a;

actions!(
    lapcraft_shell,
    [
        SelectLibrary,
        SelectCommunity,
        SelectRecord,
        SelectSettings,
        OpenPalette,
        OpenHelp,
        CloseTopOverlay,
        FocusNext,
        FocusPrev,
        PalettePrev,
        PaletteNext,
        PaletteRun,
        Quit,
    ]
);

actions!(
    lapcraft_text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
    ]
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Section {
    #[default]
    Library,
    Community,
    Record,
    Settings,
}

impl Section {
    pub(crate) const ALL: [Self; 4] =
        [Self::Library, Self::Community, Self::Record, Self::Settings];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Library => "Library",
            Self::Community => "Community",
            Self::Record => "Record",
            Self::Settings => "Settings",
        }
    }

    pub(crate) fn placeholder(self) -> &'static str {
        match self {
            Self::Library => "Library workspace placeholder",
            Self::Community => "Community workspace placeholder",
            Self::Record => "Record workspace placeholder",
            Self::Settings => "Settings workspace placeholder",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    GoTo(Section),
    ShowHelp,
    FocusTextField,
    ClearTextField,
}

impl Command {
    pub(crate) const ALL: [Self; 7] = [
        Self::GoTo(Section::Library),
        Self::GoTo(Section::Community),
        Self::GoTo(Section::Record),
        Self::GoTo(Section::Settings),
        Self::ShowHelp,
        Self::FocusTextField,
        Self::ClearTextField,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::GoTo(Section::Library) => "Go to Library",
            Self::GoTo(Section::Community) => "Go to Community",
            Self::GoTo(Section::Record) => "Go to Record",
            Self::GoTo(Section::Settings) => "Go to Settings",
            Self::ShowHelp => "Show shortcut help",
            Self::FocusTextField => "Focus text field",
            Self::ClearTextField => "Clear text field",
        }
    }
}

pub(crate) fn filter_commands(query: &str) -> Vec<Command> {
    let query = query.trim().to_lowercase();
    Command::ALL
        .into_iter()
        .filter(|command| query.is_empty() || command.label().to_lowercase().contains(&query))
        .collect()
}

pub(crate) fn move_selection(current: usize, delta: isize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    ((current as isize + delta).rem_euclid(count as isize)) as usize
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Overlay {
    Palette,
    Help,
}

pub(crate) struct ShellModel {
    section: Section,
    overlays: Vec<Overlay>,
    last_action: String,
    activations: u32,
}

impl ShellModel {
    pub(crate) fn new() -> Self {
        Self {
            section: Section::Library,
            overlays: Vec::new(),
            last_action: "Ready".to_owned(),
            activations: 0,
        }
    }

    pub(crate) fn section(&self) -> Section {
        self.section
    }

    pub(crate) fn top_overlay(&self) -> Option<Overlay> {
        self.overlays.last().copied()
    }

    pub(crate) fn has_overlay(&self, overlay: Overlay) -> bool {
        self.overlays.contains(&overlay)
    }

    pub(crate) fn last_action(&self) -> &str {
        &self.last_action
    }

    pub(crate) fn activations(&self) -> u32 {
        self.activations
    }

    pub(crate) fn select_section(&mut self, section: Section) {
        self.section = section;
        self.last_action = format!("Selected {}", section.label());
    }

    pub(crate) fn open_palette(&mut self) -> bool {
        if self.top_overlay() == Some(Overlay::Help) || self.has_overlay(Overlay::Palette) {
            return false;
        }
        self.overlays.push(Overlay::Palette);
        true
    }

    pub(crate) fn open_help(&mut self) {
        if self.top_overlay() != Some(Overlay::Help) {
            self.overlays.push(Overlay::Help);
        }
    }

    pub(crate) fn close_top_overlay(&mut self) -> Option<Overlay> {
        self.overlays.pop()
    }

    pub(crate) fn activate_content(&mut self) {
        self.activations += 1;
        self.last_action = format!("Activated placeholder control {}", self.activations);
    }

    pub(crate) fn record_action(&mut self, action: impl Into<String>) {
        self.last_action = action.into();
    }

    pub(crate) fn clear_text_field_action(&mut self) {
        self.last_action = "Cleared text field".to_owned();
    }
}

impl Default for ShellModel {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) struct TextFieldState {
    content: String,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
}

impl Default for TextFieldState {
    fn default() -> Self {
        Self {
            content: String::new(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
        }
    }
}

impl TextFieldState {
    pub(crate) fn content(&self) -> &str {
        &self.content
    }

    pub(crate) fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    pub(crate) fn selected_range_utf16(&self) -> UTF16Selection {
        UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        }
    }

    pub(crate) fn marked_range_utf16(&self) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    pub(crate) fn text_length_utf16(&self) -> usize {
        self.content.encode_utf16().count()
    }

    pub(crate) fn text_for_range_utf16(&self, range_utf16: Range<usize>) -> (String, Range<usize>) {
        let range = self.range_from_utf16(&range_utf16);
        (
            self.content[range.clone()].to_owned(),
            self.range_to_utf16(&range),
        )
    }

    pub(crate) fn unmark_text(&mut self) {
        self.marked_range = None;
    }

    pub(crate) fn set_selected_text_range_utf16(&mut self, range_utf16: Range<usize>) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
    }

    pub(crate) fn replace_text_in_range_utf16(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        self.replace_utf8_range(range, new_text);
    }

    pub(crate) fn replace_and_mark_text_in_range_utf16(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let new_text = single_line(new_text);
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.content.replace_range(range.clone(), &new_text);
        self.marked_range = if new_text.is_empty() {
            None
        } else {
            Some(range.start..range.start + new_text.len())
        };
        let cursor = range.start + new_text.len();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                let start_utf16 = insertion_start_utf16 + selected.start.min(inserted_length_utf16);
                let end_utf16 = insertion_start_utf16 + selected.end.min(inserted_length_utf16);
                self.range_from_utf16(&(start_utf16..end_utf16))
            })
            .unwrap_or(cursor..cursor);
        self.selection_reversed = false;
    }

    pub(crate) fn move_left(&mut self) {
        if self.selected_range.is_empty() {
            let offset = self.previous_boundary(self.cursor_offset());
            self.move_to(offset);
        } else {
            self.move_to(self.selected_range.start);
        }
    }

    pub(crate) fn move_right(&mut self) {
        if self.selected_range.is_empty() {
            let offset = self.next_boundary(self.cursor_offset());
            self.move_to(offset);
        } else {
            self.move_to(self.selected_range.end);
        }
    }

    pub(crate) fn select_left(&mut self) {
        let offset = self.previous_boundary(self.cursor_offset());
        self.select_to(offset);
    }

    pub(crate) fn select_right(&mut self) {
        let offset = self.next_boundary(self.cursor_offset());
        self.select_to(offset);
    }

    pub(crate) fn select_all(&mut self) {
        self.move_to(0);
        self.select_to(self.content.len());
    }

    pub(crate) fn move_home(&mut self) {
        self.move_to(0);
    }

    pub(crate) fn move_end(&mut self) {
        self.move_to(self.content.len());
    }

    pub(crate) fn backspace(&mut self) {
        if let Some(marked) = self.marked_range.clone() {
            self.replace_utf8_range(marked, "");
            return;
        }
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            let previous = self.previous_boundary(cursor);
            if previous == cursor {
                return;
            }
            self.replace_utf8_range(previous..cursor, "");
        } else {
            self.replace_utf8_range(self.selected_range.clone(), "");
        }
    }

    pub(crate) fn delete(&mut self) {
        if let Some(marked) = self.marked_range.clone() {
            self.replace_utf8_range(marked, "");
            return;
        }
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            let next = self.next_boundary(cursor);
            if next == cursor {
                return;
            }
            self.replace_utf8_range(cursor..next, "");
        } else {
            self.replace_utf8_range(self.selected_range.clone(), "");
        }
    }

    pub(crate) fn clear(&mut self) {
        self.content.clear();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
    }

    fn replace_utf8_range(&mut self, range: Range<usize>, new_text: &str) {
        let new_text = single_line(new_text);
        self.content.replace_range(range.clone(), &new_text);
        let cursor = range.start + new_text.len();
        self.selected_range = cursor..cursor;
        self.selection_reversed = false;
        self.marked_range = None;
    }

    fn move_to(&mut self, offset: usize) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
    }

    fn select_to(&mut self, offset: usize) {
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        let offset = offset.min(self.content.len());
        self.content[..offset]
            .char_indices()
            .next_back()
            .map(|(index, _)| index)
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        let offset = offset.min(self.content.len());
        self.content[offset..]
            .chars()
            .next()
            .map(|character| offset + character.len_utf8())
            .unwrap_or(self.content.len())
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for character in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += character.len_utf16();
            utf8_offset += character.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for character in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += character.len_utf8();
            utf16_offset += character.len_utf16();
        }
        utf16_offset
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }
}

fn single_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

pub(crate) struct TextField {
    id: &'static str,
    placeholder: SharedString,
    focus_handle: FocusHandle,
    state: TextFieldState,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
}

impl TextField {
    fn new(
        cx: &mut Context<Self>,
        id: &'static str,
        placeholder: &'static str,
        tab_index: isize,
    ) -> Self {
        Self {
            id,
            placeholder: placeholder.into(),
            focus_handle: cx.focus_handle().tab_index(tab_index).tab_stop(true),
            state: TextFieldState::default(),
            last_layout: None,
            last_bounds: None,
        }
    }

    fn content(&self) -> &str {
        self.state.content()
    }

    fn set_tab_stop(&mut self, tab_stop: bool) {
        self.focus_handle = self.focus_handle.clone().tab_stop(tab_stop);
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.clear();
        self.last_layout = None;
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn content_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn selection_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        self.state.backspace();
        self.content_changed(window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        self.state.delete();
        self.content_changed(window, cx);
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        self.state.move_left();
        self.selection_changed(window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        self.state.move_right();
        self.selection_changed(window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.state.select_left();
        self.selection_changed(window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.state.select_right();
        self.selection_changed(window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.state.select_all();
        self.selection_changed(window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.state.move_home();
        self.selection_changed(window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.state.move_end();
        self.selection_changed(window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.state.replace_text_in_range_utf16(None, &text);
            self.content_changed(window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        let selected = &self.state.content[self.state.selected_range.clone()];
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        let selected = &self.state.content[self.state.selected_range.clone()];
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
            self.state.replace_text_in_range_utf16(None, "");
            self.content_changed(window, cx);
        }
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let (text, actual) = self.state.text_for_range_utf16(range_utf16);
        actual_range.replace(actual);
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(self.state.selected_range_utf16())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.state.marked_range_utf16()
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.unmark_text();
        self.content_changed(window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.replace_text_in_range_utf16(range_utf16, text);
        self.content_changed(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.replace_and_mark_text_in_range_utf16(
            range_utf16,
            new_text,
            new_selected_range_utf16,
        );
        self.content_changed(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text.as_ref() != self.state.content() {
            return None;
        }
        let range = self.state.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(range.start),
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(range.end),
                bounds.bottom(),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text.as_ref() != self.state.content() {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x);
        Some(self.state.offset_to_utf16(utf8_index))
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.set_selected_text_range_utf16(range_utf16);
        self.selection_changed(window, cx);
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.state.text_length_utf16())
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

struct TextElement {
    input: Entity<TextField>,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.state.content().to_owned();
        let placeholder = input.placeholder.clone();
        let selected_range = input.state.selected_range.clone();
        let marked_range = input.state.marked_range.clone();
        let cursor = input.state.cursor_offset();
        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            (placeholder, hsla(0., 0., 0.45, 0.8))
        } else {
            (SharedString::from(content), style.color)
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked_range) = marked_range.as_ref() {
            vec![
                TextRun {
                    len: marked_range.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len().saturating_sub(marked_range.end),
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        let cursor_pos = line.x_for_index(cursor);
        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_pos, bounds.top()),
                        size(px(2.), bounds.bottom() - bounds.top()),
                    ),
                    rgb(COLOR_ACCENT),
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(
                            bounds.left() + line.x_for_index(selected_range.start),
                            bounds.top(),
                        ),
                        point(
                            bounds.left() + line.x_for_index(selected_range.end),
                            bounds.bottom(),
                        ),
                    ),
                    rgba(0x60a5fa55),
                )),
                None,
            )
        };
        PrepaintState {
            line: Some(line),
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection);
        }
        let line = prepaint.line.take().expect("shaped line");
        line.paint(
            bounds.origin,
            window.line_height(),
            gpui::TextAlign::Left,
            None,
            window,
            cx,
        )
        .expect("paint shaped line");

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextField {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(self.id)
            .flex()
            .items_center()
            .key_context("TextInput")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .bg(rgb(COLOR_SURFACE))
            .border_2()
            .border_color(rgb(COLOR_BORDER))
            .focus(|style| style.border_color(rgb(COLOR_ACCENT)))
            .rounded_md()
            .h(px(36.))
            .line_height(px(24.))
            .text_size(px(14.))
            .text_color(rgb(COLOR_TEXT))
            .child(
                div()
                    .w_full()
                    .px(px(8.))
                    .child(TextElement { input: cx.entity() }),
            )
    }
}

struct Shell {
    model: ShellModel,
    focus_handle: FocusHandle,
    nav_handles: Vec<FocusHandle>,
    content_handle: FocusHandle,
    help_handle: FocusHandle,
    ime_field: Entity<TextField>,
    palette_field: Entity<TextField>,
    palette_selected: usize,
    overlay_focus: Vec<Option<FocusHandle>>,
    _palette_subscription: Subscription,
}

impl Shell {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle().tab_stop(false);
        let nav_handles = Section::ALL
            .iter()
            .enumerate()
            .map(|(index, _)| {
                cx.focus_handle()
                    .tab_index((index + 1) as isize)
                    .tab_stop(true)
            })
            .collect();
        let content_handle = cx.focus_handle().tab_index(5).tab_stop(true);
        let ime_field =
            cx.new(|cx| TextField::new(cx, "ime-field", "Type here to test typing and IME", 6));
        let palette_field = cx.new(|cx| TextField::new(cx, "palette-field", "Type a command", 100));
        let help_handle = cx.focus_handle().tab_index(101).tab_stop(true);
        let _palette_subscription = cx.observe(&palette_field, |this, _, cx| {
            this.palette_selected = 0;
            cx.notify();
        });
        window.focus(&focus_handle, cx);
        Self {
            model: ShellModel::new(),
            focus_handle,
            nav_handles,
            content_handle,
            help_handle,
            ime_field,
            palette_field,
            palette_selected: 0,
            overlay_focus: Vec::new(),
            _palette_subscription,
        }
    }

    fn set_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.model.select_section(section);
        cx.notify();
    }

    fn select_library(&mut self, _: &SelectLibrary, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_section(Section::Library, cx);
    }

    fn select_community(
        &mut self,
        _: &SelectCommunity,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_section(Section::Community, cx);
    }

    fn select_record(&mut self, _: &SelectRecord, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_section(Section::Record, cx);
    }

    fn select_settings(
        &mut self,
        _: &SelectSettings,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_section(Section::Settings, cx);
    }

    fn open_palette(&mut self, _: &OpenPalette, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.top_overlay() == Some(Overlay::Palette) {
            let handle = self.palette_field.read(cx).focus_handle.clone();
            window.focus(&handle, cx);
            return;
        }
        if !self.model.open_palette() {
            return;
        }
        self.overlay_focus.push(window.focused(cx));
        self.palette_selected = 0;
        self.palette_field
            .update(cx, |field, cx| field.clear(window, cx));
        let handle = self.palette_field.read(cx).focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    fn show_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.top_overlay() == Some(Overlay::Help) {
            window.focus(&self.help_handle, cx);
            return;
        }
        self.overlay_focus.push(window.focused(cx));
        self.model.open_help();
        window.focus(&self.help_handle, cx);
        cx.notify();
    }

    fn open_help(&mut self, _: &OpenHelp, window: &mut Window, cx: &mut Context<Self>) {
        self.show_help(window, cx);
    }

    fn dismiss_top_overlay(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Overlay> {
        let overlay = self.model.close_top_overlay()?;
        let restore = self.overlay_focus.pop().flatten();
        if overlay == Overlay::Palette {
            self.palette_field
                .update(cx, |field, cx| field.clear(window, cx));
        }
        if let Some(handle) = restore {
            window.focus(&handle, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
        Some(overlay)
    }

    fn close_top_overlay(
        &mut self,
        _: &CloseTopOverlay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _ = self.dismiss_top_overlay(window, cx);
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }

    fn palette_move(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.model.top_overlay() != Some(Overlay::Palette) {
            return;
        }
        let query = self.palette_field.read(cx).content().to_owned();
        let count = filter_commands(&query).len();
        self.palette_selected = move_selection(self.palette_selected, delta, count);
        cx.notify();
    }

    fn palette_prev(&mut self, _: &PalettePrev, _window: &mut Window, cx: &mut Context<Self>) {
        self.palette_move(-1, cx);
    }

    fn palette_next(&mut self, _: &PaletteNext, _window: &mut Window, cx: &mut Context<Self>) {
        self.palette_move(1, cx);
    }

    fn selected_palette_command(&self, cx: &App) -> Option<Command> {
        let query = self.palette_field.read(cx).content().to_owned();
        let commands = filter_commands(&query);
        if commands.is_empty() {
            return None;
        }
        commands
            .get(self.palette_selected.min(commands.len() - 1))
            .copied()
    }

    fn palette_run(&mut self, _: &PaletteRun, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.top_overlay() != Some(Overlay::Palette) {
            return;
        }
        let Some(command) = self.selected_palette_command(cx) else {
            return;
        };
        let _ = self.dismiss_top_overlay(window, cx);
        self.run_command(command, window, cx);
    }

    fn run_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::GoTo(section) => self.model.select_section(section),
            Command::ShowHelp => self.show_help(window, cx),
            Command::FocusTextField => {
                let handle = self.ime_field.read(cx).focus_handle.clone();
                window.focus(&handle, cx);
                self.model.record_action("Focused text field");
            }
            Command::ClearTextField => {
                self.ime_field
                    .update(cx, |field, cx| field.clear(window, cx));
                self.model.clear_text_field_action();
            }
        }
        cx.notify();
    }

    fn quit(&mut self, _: &Quit, _window: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }

    fn render_sidebar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w(px(200.))
            .h_full()
            .p_3()
            .bg(rgb(COLOR_SIDEBAR))
            .border_r_1()
            .border_color(rgb(COLOR_BORDER))
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("LapCraft"),
            )
            .children(Section::ALL.iter().enumerate().map(|(index, section)| {
                let section = *section;
                let handle = self.nav_handles[index].clone();
                let focused = handle.is_focused(window);
                let active = self.model.section() == section;
                let border = if focused {
                    rgb(COLOR_ACCENT)
                } else {
                    rgb(COLOR_BORDER)
                };
                let background = if active {
                    rgb(COLOR_ACTIVE)
                } else if focused {
                    rgb(COLOR_SURFACE)
                } else {
                    rgb(COLOR_SIDEBAR)
                };
                div()
                    .id(("nav", index))
                    .track_focus(&handle)
                    .h(px(40.))
                    .px_3()
                    .flex()
                    .items_center()
                    .border_2()
                    .border_color(border)
                    .rounded_md()
                    .bg(background)
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(COLOR_SURFACE)))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_section(section, cx)))
                    .child(section.label())
            }))
    }

    fn render_workspace(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let section = self.model.section();
        let content_focused = self.content_handle.is_focused(window);
        let content_border = if content_focused {
            rgb(COLOR_ACCENT)
        } else {
            rgb(COLOR_BORDER)
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .p_6()
            .gap_4()
            .bg(rgb(COLOR_BACKGROUND))
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(section.label()),
            )
            .child(
                div()
                    .text_color(rgb(COLOR_MUTED))
                    .child(section.placeholder()),
            )
            .child(
                div()
                    .id("placeholder-action")
                    .track_focus(&self.content_handle)
                    .h(px(40.))
                    .px_4()
                    .flex()
                    .items_center()
                    .border_2()
                    .border_color(content_border)
                    .rounded_md()
                    .bg(rgb(COLOR_SURFACE))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x1e293b)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.activate_content();
                        cx.notify();
                    }))
                    .child(format!(
                        "Placeholder action ({})",
                        self.model.activations()
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_color(rgb(COLOR_MUTED))
                            .child("Text input (IME test)"),
                    )
                    .child(self.ime_field.clone()),
            )
            .child(
                div()
                    .text_color(rgb(COLOR_MUTED))
                    .child(format!("Status: {}", self.model.last_action())),
            )
            .child(
                div()
                    .text_color(rgb(COLOR_MUTED))
                    .child("Tab moves focus. Enter or Space activates a focused button. Escape closes the topmost overlay."),
            )
    }

    fn render_palette(&self, cx: &mut Context<Self>) -> Div {
        let query = self.palette_field.read(cx).content().to_owned();
        let commands = filter_commands(&query);
        let selected = if commands.is_empty() {
            0
        } else {
            self.palette_selected.min(commands.len() - 1)
        };
        let rows = if commands.is_empty() {
            div()
                .px_2()
                .py_2()
                .text_color(rgb(COLOR_MUTED))
                .child("No matching commands")
        } else {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .children(commands.iter().enumerate().map(|(index, command)| {
                    let is_selected = index == selected;
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .py_2()
                        .rounded_md()
                        .bg(if is_selected {
                            rgb(COLOR_ACTIVE)
                        } else {
                            rgb(COLOR_SURFACE)
                        })
                        .border_1()
                        .border_color(if is_selected {
                            rgb(COLOR_ACCENT)
                        } else {
                            rgb(COLOR_BORDER)
                        })
                        .child(command.label())
                }))
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_center()
            .bg(rgba(0x000000bb))
            .occlude()
            .child(
                div()
                    .id("palette-overlay")
                    .key_context("Palette")
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w(px(520.))
                    .p_4()
                    .rounded_md()
                    .bg(rgb(COLOR_SIDEBAR))
                    .border_1()
                    .border_color(rgb(COLOR_ACCENT))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .child("Command palette"),
                    )
                    .child(self.palette_field.clone())
                    .child(rows)
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(COLOR_MUTED))
                            .child("Up and Down move. Enter runs. Escape closes."),
                    ),
            )
    }

    fn render_help(&self) -> Div {
        let modifier = if cfg!(target_os = "macos") {
            "Command"
        } else {
            "Control"
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_center()
            .bg(rgba(0x000000bb))
            .occlude()
            .child(
                div()
                    .id("help-overlay")
                    .key_context("HelpOverlay")
                    .track_focus(&self.help_handle)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(560.))
                    .p_6()
                    .rounded_md()
                    .bg(rgb(COLOR_SIDEBAR))
                    .border_2()
                    .border_color(rgb(COLOR_ACCENT))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .child("Keyboard shortcuts"),
                    )
                    .child(shortcut_row(
                        format!("{modifier}+1 to {modifier}+4"),
                        "Select Library, Community, Record or Settings",
                    ))
                    .child(shortcut_row(
                        format!("{modifier}+K"),
                        "Open the command palette",
                    ))
                    .child(shortcut_row("F1", "Open shortcut help"))
                    .child(shortcut_row("?", "Open shortcut help outside text fields"))
                    .child(shortcut_row("Tab / Shift-Tab", "Move focus"))
                    .child(shortcut_row("Enter / Space", "Activate a focused button"))
                    .child(shortcut_row("Up / Down", "Move palette selection"))
                    .child(shortcut_row("Enter", "Run palette command"))
                    .child(shortcut_row("Escape", "Close the topmost overlay"))
                    .child(
                        div()
                            .mt_2()
                            .text_color(rgb(COLOR_MUTED))
                            .child("Escape closes this overlay."),
                    ),
            )
    }
}

fn shortcut_row(keys: impl Into<SharedString>, description: &'static str) -> Div {
    div()
        .flex()
        .justify_between()
        .gap_4()
        .child(div().w(px(220.)).child(keys.into()))
        .child(description)
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let top_overlay = self.model.top_overlay();
        let overlay_open = top_overlay.is_some();
        for (index, handle) in self.nav_handles.iter_mut().enumerate() {
            *handle = handle
                .clone()
                .tab_index((index + 1) as isize)
                .tab_stop(!overlay_open);
        }
        self.content_handle = self
            .content_handle
            .clone()
            .tab_index(5)
            .tab_stop(!overlay_open);
        self.help_handle = self
            .help_handle
            .clone()
            .tab_index(101)
            .tab_stop(top_overlay == Some(Overlay::Help));
        self.ime_field
            .update(cx, |field, _| field.set_tab_stop(!overlay_open));
        self.palette_field.update(cx, |field, _| {
            field.set_tab_stop(top_overlay == Some(Overlay::Palette));
        });

        let palette_open = self.model.has_overlay(Overlay::Palette);
        let help_open = self.model.has_overlay(Overlay::Help);
        let mut root = div()
            .id("shell-root")
            .key_context("Shell")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_library))
            .on_action(cx.listener(Self::select_community))
            .on_action(cx.listener(Self::select_record))
            .on_action(cx.listener(Self::select_settings))
            .on_action(cx.listener(Self::open_palette))
            .on_action(cx.listener(Self::open_help))
            .on_action(cx.listener(Self::close_top_overlay))
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .on_action(cx.listener(Self::palette_prev))
            .on_action(cx.listener(Self::palette_next))
            .on_action(cx.listener(Self::palette_run))
            .on_action(cx.listener(Self::quit))
            .relative()
            .size_full()
            .flex()
            .bg(rgb(COLOR_BACKGROUND))
            .text_color(rgb(COLOR_TEXT))
            .text_size(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .size_full()
                    .child(self.render_sidebar(window, cx))
                    .child(self.render_workspace(window, cx)),
            );
        if palette_open {
            root = root.child(self.render_palette(cx));
        }
        if help_open {
            root = root.child(self.render_help());
        }
        root
    }
}

fn load_binding(
    cx: &App,
    keystroke: &str,
    action: Box<dyn Action>,
    context: Option<&str>,
) -> KeyBinding {
    let predicate = context.map(|context| {
        Rc::new(KeyBindingContextPredicate::parse(context).expect("valid key context"))
    });
    KeyBinding::load(keystroke, action, predicate, false, None, cx).expect("valid key binding")
}

const HELP_SHORTCUT_CONTEXT: &str = "Shell && !TextInput";

fn bind_keys(cx: &mut App) {
    let bindings = [
        load_binding(cx, "secondary-1", Box::new(SelectLibrary), Some("Shell")),
        load_binding(cx, "secondary-2", Box::new(SelectCommunity), Some("Shell")),
        load_binding(cx, "secondary-3", Box::new(SelectRecord), Some("Shell")),
        load_binding(cx, "secondary-4", Box::new(SelectSettings), Some("Shell")),
        load_binding(cx, "secondary-k", Box::new(OpenPalette), Some("Shell")),
        load_binding(cx, "f1", Box::new(OpenHelp), Some(HELP_SHORTCUT_CONTEXT)),
        load_binding(cx, "?", Box::new(OpenHelp), Some(HELP_SHORTCUT_CONTEXT)),
        load_binding(cx, "escape", Box::new(CloseTopOverlay), Some("Shell")),
        load_binding(cx, "tab", Box::new(FocusNext), Some("Shell")),
        load_binding(cx, "shift-tab", Box::new(FocusPrev), Some("Shell")),
        load_binding(cx, "up", Box::new(PalettePrev), Some("Palette")),
        load_binding(cx, "down", Box::new(PaletteNext), Some("Palette")),
        load_binding(cx, "enter", Box::new(PaletteRun), Some("Palette")),
        load_binding(cx, "secondary-q", Box::new(Quit), Some("Shell")),
        load_binding(cx, "backspace", Box::new(Backspace), Some("TextInput")),
        load_binding(cx, "delete", Box::new(Delete), Some("TextInput")),
        load_binding(cx, "left", Box::new(Left), Some("TextInput")),
        load_binding(cx, "right", Box::new(Right), Some("TextInput")),
        load_binding(cx, "shift-left", Box::new(SelectLeft), Some("TextInput")),
        load_binding(cx, "shift-right", Box::new(SelectRight), Some("TextInput")),
        load_binding(cx, "secondary-a", Box::new(SelectAll), Some("TextInput")),
        load_binding(cx, "home", Box::new(Home), Some("TextInput")),
        load_binding(cx, "end", Box::new(End), Some("TextInput")),
        load_binding(cx, "secondary-v", Box::new(Paste), Some("TextInput")),
        load_binding(cx, "secondary-c", Box::new(Copy), Some("TextInput")),
        load_binding(cx, "secondary-x", Box::new(Cut), Some("TextInput")),
    ];
    cx.bind_keys(bindings);
}

pub fn run_shell() -> gpui::Result<()> {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            bind_keys(cx);
            let bounds = Bounds::centered(None, size(px(1040.), px(680.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("LapCraft".into()),
                        ..Default::default()
                    }),
                    app_id: Some("io.github.jlai403.lapcraft".to_owned()),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| Shell::new(window, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    Ok(())
}

#[cfg(test)]
mod tests {
    use gpui::{KeyContext, TestAppContext, VisualTestContext};

    use super::*;

    fn with_shell(test: impl FnOnce(Entity<Shell>, &mut VisualTestContext)) {
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (shell, cx) = app.add_window_view(Shell::new);
        test(shell, cx);
    }

    fn tab_stops(
        shell: &Entity<Shell>,
        cx: &mut VisualTestContext,
    ) -> (Vec<bool>, bool, bool, bool, bool) {
        shell.read_with(cx, |shell, cx| {
            (
                shell
                    .nav_handles
                    .iter()
                    .map(|handle| handle.tab_stop)
                    .collect(),
                shell.content_handle.tab_stop,
                shell.ime_field.read(cx).focus_handle.tab_stop,
                shell.palette_field.read(cx).focus_handle.tab_stop,
                shell.help_handle.tab_stop,
            )
        })
    }

    #[test]
    fn section_selection_updates_the_active_section() {
        let mut model = ShellModel::new();
        assert_eq!(model.section(), Section::Library);
        for section in Section::ALL {
            model.select_section(section);
            assert_eq!(model.section(), section);
            assert_eq!(model.last_action(), format!("Selected {}", section.label()));
        }
    }

    #[test]
    fn command_filter_matches_labels_case_insensitively() {
        assert_eq!(filter_commands("").len(), Command::ALL.len());
        assert_eq!(
            filter_commands("lib"),
            vec![Command::GoTo(Section::Library)]
        );
        assert_eq!(filter_commands("HELP"), vec![Command::ShowHelp]);
        assert_eq!(
            filter_commands("text"),
            vec![Command::FocusTextField, Command::ClearTextField]
        );
        assert!(filter_commands("no such command").is_empty());
    }

    #[test]
    fn palette_selection_wraps_and_handles_empty_lists() {
        assert_eq!(move_selection(0, -1, 3), 2);
        assert_eq!(move_selection(2, 1, 3), 0);
        assert_eq!(move_selection(1, 1, 3), 2);
        assert_eq!(move_selection(5, 1, 0), 0);
    }

    #[test]
    fn escape_closes_only_the_topmost_overlay() {
        let mut model = ShellModel::new();
        assert!(model.open_palette());
        model.open_help();
        assert_eq!(model.top_overlay(), Some(Overlay::Help));
        assert_eq!(model.close_top_overlay(), Some(Overlay::Help));
        assert_eq!(model.top_overlay(), Some(Overlay::Palette));
        assert!(model.has_overlay(Overlay::Palette));
        assert_eq!(model.close_top_overlay(), Some(Overlay::Palette));
        assert_eq!(model.top_overlay(), None);
        assert_eq!(model.close_top_overlay(), None);
    }

    #[test]
    fn palette_does_not_open_above_help() {
        let mut model = ShellModel::new();
        model.open_help();
        assert!(!model.open_palette());
        assert_eq!(model.top_overlay(), Some(Overlay::Help));
        assert!(!model.has_overlay(Overlay::Palette));

        assert_eq!(model.close_top_overlay(), Some(Overlay::Help));
        assert!(model.open_palette());
        assert_eq!(model.top_overlay(), Some(Overlay::Palette));
        assert!(!model.open_palette());
    }

    #[test]
    fn unmodified_help_shortcuts_require_shell_without_text_input() {
        let predicate = KeyBindingContextPredicate::parse(HELP_SHORTCUT_CONTEXT).unwrap();
        let shell = [KeyContext::parse("Shell").unwrap()];
        let shell_text_input = [
            KeyContext::parse("Shell").unwrap(),
            KeyContext::parse("TextInput").unwrap(),
        ];
        assert!(predicate.eval(&shell));
        assert!(!predicate.eval(&shell_text_input));
    }

    #[test]
    fn overlay_tab_stops_disable_background_controls() {
        with_shell(|shell, cx| {
            assert_eq!(
                tab_stops(&shell, cx),
                (vec![true, true, true, true], true, true, false, false)
            );

            cx.simulate_keystrokes("secondary-k");
            assert_eq!(
                tab_stops(&shell, cx),
                (vec![false, false, false, false], false, false, true, false)
            );
            let palette_focus = shell.read_with(cx, |shell, cx| {
                shell.palette_field.read(cx).focus_handle.clone()
            });
            cx.simulate_keystrokes("tab");
            assert_eq!(
                cx.update(|window, cx| window.focused(cx).map(|handle| handle == palette_focus)),
                Some(true)
            );

            cx.simulate_keystrokes("escape");
            assert_eq!(
                tab_stops(&shell, cx),
                (vec![true, true, true, true], true, true, false, false)
            );

            cx.simulate_keystrokes("f1");
            assert_eq!(
                tab_stops(&shell, cx),
                (vec![false, false, false, false], false, false, false, true)
            );
            let help_focus = shell.read_with(cx, |shell, _| shell.help_handle.clone());
            cx.simulate_keystrokes("tab");
            assert_eq!(
                cx.update(|window, cx| window.focused(cx).map(|handle| handle == help_focus)),
                Some(true)
            );
        });
    }

    #[test]
    fn palette_stays_closed_while_help_is_open() {
        with_shell(|shell, cx| {
            cx.simulate_keystrokes("f1");
            let help_focus = shell.read_with(cx, |shell, _| shell.help_handle.clone());
            cx.simulate_keystrokes("secondary-k");
            assert_eq!(
                shell.read_with(cx, |shell, _| shell.model.top_overlay()),
                Some(Overlay::Help)
            );
            assert!(!shell.read_with(cx, |shell, _| shell.model.has_overlay(Overlay::Palette)));
            assert_eq!(
                cx.update(|window, cx| window.focused(cx).map(|handle| handle == help_focus)),
                Some(true)
            );
        });
    }

    #[test]
    fn unmodified_help_shortcuts_do_not_fire_in_text_field() {
        with_shell(|shell, cx| {
            let ime_focus = shell.read_with(cx, |shell, cx| {
                shell.ime_field.read(cx).focus_handle.clone()
            });
            cx.update(|window, cx| window.focus(&ime_focus, cx));
            cx.simulate_keystrokes("f1 ?");
            assert_eq!(
                shell.read_with(cx, |shell, _| shell.model.top_overlay()),
                None
            );

            let content_focus = shell.read_with(cx, |shell, _| shell.content_handle.clone());
            cx.update(|window, cx| window.focus(&content_focus, cx));
            cx.simulate_keystrokes("f1");
            assert_eq!(
                shell.read_with(cx, |shell, _| shell.model.top_overlay()),
                Some(Overlay::Help)
            );
        });
    }

    #[test]
    fn content_control_activation_updates_status() {
        let mut model = ShellModel::new();
        assert_eq!(model.activations(), 0);
        model.activate_content();
        model.activate_content();
        assert_eq!(model.activations(), 2);
        assert_eq!(model.last_action(), "Activated placeholder control 2");
    }

    #[test]
    fn text_field_edits_with_arrows_selection_and_backspace() {
        let mut field = TextFieldState::default();
        field.replace_text_in_range_utf16(None, "abc");
        field.move_left();
        field.replace_text_in_range_utf16(None, "X");
        assert_eq!(field.content(), "abXc");

        field.move_home();
        field.move_right();
        field.replace_text_in_range_utf16(None, "Y");
        assert_eq!(field.content(), "aYbXc");

        field.backspace();
        assert_eq!(field.content(), "abXc");

        field.select_all();
        field.replace_text_in_range_utf16(None, "z");
        assert_eq!(field.content(), "z");

        field.clear();
        field.replace_text_in_range_utf16(None, "abc");
        field.move_home();
        field.delete();
        assert_eq!(field.content(), "bc");

        field.clear();
        field.replace_text_in_range_utf16(None, "a🙂b");
        field.move_home();
        field.move_right();
        field.move_right();
        field.backspace();
        assert_eq!(field.content(), "ab");

        field.move_home();
        field.select_right();
        field.replace_text_in_range_utf16(None, "Q");
        assert_eq!(field.content(), "Qb");
    }

    #[test]
    fn text_field_normalizes_line_breaks_to_single_line() {
        let mut field = TextFieldState::default();
        field.replace_text_in_range_utf16(None, "a\nb\r\nc");
        assert_eq!(field.content(), "a b c");
    }

    #[test]
    fn text_field_composes_and_commits_ime_text() {
        let mut field = TextFieldState::default();
        field.replace_text_in_range_utf16(None, "ab");
        field.replace_and_mark_text_in_range_utf16(None, "にほ", Some(1..2));
        assert_eq!(field.content(), "abにほ");
        assert_eq!(field.marked_range_utf16(), Some(2..4));

        field.replace_and_mark_text_in_range_utf16(None, "日本", Some(1..2));
        assert_eq!(field.content(), "ab日本");
        assert_eq!(field.marked_range_utf16(), Some(2..4));

        field.replace_text_in_range_utf16(None, "日本");
        assert_eq!(field.content(), "ab日本");
        assert_eq!(field.marked_range_utf16(), None);
        assert_eq!(field.text_length_utf16(), 4);
    }

    #[test]
    fn text_field_selection_and_range_reads_use_utf16() {
        let mut field = TextFieldState::default();
        field.replace_text_in_range_utf16(None, "a🙂b");
        field.set_selected_text_range_utf16(1..3);
        let selection = field.selected_range_utf16();
        assert_eq!(selection.range, 1..3);
        assert!(!selection.reversed);
        assert_eq!(field.text_for_range_utf16(1..3).0, "🙂");
    }
}
