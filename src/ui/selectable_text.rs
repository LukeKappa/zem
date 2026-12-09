use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, CursorStyle, Element, ElementId, EntityId, FocusHandle,
    GlobalElementId, Half, HighlightStyle, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, SharedString, StyledText, TextLayout, Window, fill, point, px,
};

/// Active selection gesture inside an `EmailViewer`.
#[derive(Debug, Clone, PartialEq)]
pub enum SelectionMode {
    None,
    Drag {
        anchor: Point<Pixels>,
        head: Point<Pixels>,
        dragging: bool,
    },
    Word {
        point: Point<Pixels>,
    },
    Block {
        point: Point<Pixels>,
    },
}

impl Default for SelectionMode {
    fn default() -> Self {
        Self::None
    }
}

/// Shared selection state across all `SelectableText` elements inside an `EmailViewer`.
#[derive(Debug, Default)]
pub struct TextSelectionState {
    pub mode: SelectionMode,
    /// Selected text fragments collected during paint: `(top_y, left_x, text)`.
    fragments: Vec<(f32, f32, String)>,
}

impl TextSelectionState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_frame(&mut self) {
        self.fragments.clear();
    }

    pub fn begin_selection(&mut self, pos: Point<Pixels>, click_count: usize) {
        self.fragments.clear();
        self.mode = if click_count >= 3 {
            SelectionMode::Block { point: pos }
        } else if click_count == 2 {
            SelectionMode::Word { point: pos }
        } else {
            SelectionMode::Drag {
                anchor: pos,
                head: pos,
                dragging: true,
            }
        };
    }

    pub fn update_drag(&mut self, pos: Point<Pixels>) {
        if let SelectionMode::Drag { head, dragging, .. } = &mut self.mode {
            if *dragging {
                *head = pos;
            }
        }
    }

    pub fn end_drag(&mut self) {
        if let SelectionMode::Drag { dragging, .. } = &mut self.mode {
            *dragging = false;
        }
    }

    pub fn is_dragging(&self) -> bool {
        matches!(self.mode, SelectionMode::Drag { dragging: true, .. })
    }

    /// True when the current drag moved far enough to count as a text selection rather than a click.
    pub fn is_drag_gesture(&self) -> bool {
        match self.mode {
            SelectionMode::Drag { anchor, head, .. } => {
                let dx = (head.x - anchor.x).abs();
                let dy = (head.y - anchor.y).abs();
                dx > px(3.) || dy > px(3.)
            }
            SelectionMode::Word { .. } | SelectionMode::Block { .. } => true,
            SelectionMode::None => false,
        }
    }

    pub fn has_selection(&self) -> bool {
        !self.fragments.is_empty()
    }

    pub fn clear(&mut self) {
        self.mode = SelectionMode::None;
        self.fragments.clear();
    }

    pub fn record_fragment(&mut self, top_y: f32, left_x: f32, text: String) {
        if !text.is_empty() {
            self.fragments.push((top_y, left_x, text));
        }
    }

    /// Join all currently selected fragments in visual reading order (top-to-bottom, left-to-right).
    pub fn selected_text(&self) -> Option<String> {
        if self.fragments.is_empty() {
            return None;
        }
        let mut sorted = self.fragments.clone();
        sorted.sort_by(|a, b| {
            if (a.0 - b.0).abs() < 4.0 {
                a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)
            }
        });

        let mut out = String::new();
        let mut prev_y: Option<f32> = None;
        for (y, _x, text) in sorted {
            if let Some(py) = prev_y {
                if (y - py).abs() < 4.0 {
                    if !out.ends_with(' ') && !text.starts_with(' ') {
                        out.push(' ');
                    }
                } else {
                    out.push('\n');
                }
            }
            out.push_str(&text);
            prev_y = Some(y);
        }
        (!out.is_empty()).then_some(out)
    }
}

/// A GPUI element that renders styled text with optional clickable links and full
/// mouse drag / double-click / triple-click selection coordinated via `TextSelectionState`.
pub struct SelectableText {
    id: ElementId,
    text: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    links: Rc<Vec<(Range<usize>, String)>>,
    selection_state: Rc<RefCell<TextSelectionState>>,
    selection_color: Hsla,
    styled_text: StyledText,
}

impl SelectableText {
    pub fn new(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
        links: Vec<(Range<usize>, String)>,
        selection_state: Rc<RefCell<TextSelectionState>>,
        selection_color: Hsla,
    ) -> Self {
        let text: SharedString = text.into();
        Self {
            id: id.into(),
            styled_text: StyledText::new(text.clone()),
            text,
            highlights,
            links: Rc::new(links),
            selection_state,
            selection_color,
        }
    }

    fn link_for_position(
        layout: &TextLayout,
        links: &[(Range<usize>, String)],
        position: Point<Pixels>,
    ) -> Option<String> {
        if links.is_empty() {
            return None;
        }
        let offset = layout.index_for_position(position).ok()?;
        for (range, url) in links {
            if range.contains(&offset) {
                return Some(url.clone());
            }
        }
        None
    }

    fn snap_char_boundary(&self, idx: usize) -> usize {
        let mut i = idx.min(self.text.len());
        while i > 0 && !self.text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    fn compute_selection(
        &self,
        layout: &TextLayout,
        bounds: &Bounds<Pixels>,
    ) -> Option<Range<usize>> {
        if self.text.is_empty() {
            return None;
        }
        let state = self.selection_state.borrow();
        match state.mode {
            SelectionMode::None => None,
            SelectionMode::Block { point } => {
                if bounds.contains(&point) {
                    Some(0..self.text.len())
                } else {
                    None
                }
            }
            SelectionMode::Word { point } => {
                if !bounds.contains(&point) {
                    return None;
                }
                let offset = match layout.index_for_position(point) {
                    Ok(i) | Err(i) => i,
                };
                let range = word_range_at(&self.text, offset);
                (!range.is_empty()).then_some(range)
            }
            SelectionMode::Drag { anchor, head, .. } => {
                if !state.is_drag_gesture() {
                    return None;
                }
                let line_height = layout.line_height();
                if line_height <= px(0.) {
                    return None;
                }

                // Order endpoints in reading order (top-to-bottom, or left-to-right on same line)
                let same_line = (anchor.y - head.y).abs() < line_height.half();
                let (start_pt, end_pt) = if same_line {
                    if anchor.x <= head.x {
                        (anchor, head)
                    } else {
                        (head, anchor)
                    }
                } else if anchor.y < head.y {
                    (anchor, head)
                } else {
                    (head, anchor)
                };

                // Quick vertical reject if block is completely above or below the drag span
                if bounds.bottom() < start_pt.y || bounds.top() > end_pt.y {
                    return None;
                }

                let raw_start = if start_pt.y < bounds.top() {
                    0
                } else {
                    match layout.index_for_position(start_pt) {
                        Ok(i) | Err(i) => i,
                    }
                };
                let raw_end = if end_pt.y > bounds.bottom() {
                    self.text.len()
                } else {
                    match layout.index_for_position(end_pt) {
                        Ok(i) | Err(i) => i,
                    }
                };

                let start = self.snap_char_boundary(raw_start.min(raw_end));
                let end = self.snap_char_boundary(raw_start.max(raw_end));
                (start < end).then_some(start..end)
            }
        }
    }

    fn paint_selection(
        range: &Range<usize>,
        layout: &TextLayout,
        bounds: &Bounds<Pixels>,
        color: Hsla,
        window: &mut Window,
    ) {
        let Some(start_pos) = layout.position_for_index(range.start) else {
            return;
        };
        let end_pos = layout
            .position_for_index(range.end)
            .unwrap_or_else(|| point(bounds.right(), start_pos.y));

        let line_height = layout.line_height();

        if (start_pos.y - end_pos.y).abs() < px(1.) {
            let right = end_pos.x.max(start_pos.x + px(4.));
            window.paint_quad(fill(
                Bounds::from_corners(start_pos, point(right, start_pos.y + line_height)),
                color,
            ));
        } else {
            // First line
            window.paint_quad(fill(
                Bounds::from_corners(
                    start_pos,
                    point(bounds.right(), start_pos.y + line_height),
                ),
                color,
            ));
            // Middle full lines
            if end_pos.y > start_pos.y + line_height + px(1.) {
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(bounds.left(), start_pos.y + line_height),
                        point(bounds.right(), end_pos.y),
                    ),
                    color,
                ));
            }
            // Last line
            if end_pos.x > bounds.left() {
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(bounds.left(), end_pos.y),
                        point(end_pos.x, end_pos.y + line_height),
                    ),
                    color,
                ));
            }
        }
    }
}

impl IntoElement for SelectableText {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SelectableText {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_element_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text_style = window.text_style();
        let mut runs = Vec::new();
        let mut ix = 0;
        let len = self.text.len();

        for (range, highlight) in &self.highlights {
            let start = range.start.min(len);
            let end = range.end.min(len);
            if start >= end || start < ix {
                continue;
            }
            if ix < start {
                runs.push(text_style.clone().to_run(start - ix));
            }
            runs.push(text_style.clone().highlight(*highlight).to_run(end - start));
            ix = end;
        }
        if ix < len {
            runs.push(text_style.to_run(len - ix));
        }

        self.styled_text = StyledText::new(self.text.clone()).with_runs(runs);
        let (layout_id, _) =
            self.styled_text
                .request_layout(global_element_id, inspector_id, window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.styled_text
            .prepaint(id, inspector_id, bounds, &mut (), window, cx);
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let text_layout = self.styled_text.layout().clone();

        self.styled_text
            .paint(global_id, None, bounds, &mut (), &mut (), window, cx);

        // Compute and paint translucent selection highlight over text (matches gpui-component Inline).
        if let Some(range) = self.compute_selection(&text_layout, &bounds) {
            Self::paint_selection(&range, &text_layout, &bounds, self.selection_color, window);
            if let Some(slice) = self.text.get(range) {
                self.selection_state.borrow_mut().record_fragment(
                    f32::from(bounds.top()),
                    f32::from(bounds.left()),
                    slice.to_string(),
                );
            }
        }

        // Cursor: I-beam over text, pointing hand when hovering a clickable link.
        let mouse_pos = window.mouse_position();
        if Self::link_for_position(&text_layout, &self.links, mouse_pos).is_some() {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        } else {
            window.set_cursor_style(CursorStyle::IBeam, hitbox);
        }

        // Click-to-open link on mouse-up only when the user did NOT drag-select.
        if !self.links.is_empty() {
            let links = self.links.clone();
            let layout = text_layout;
            let sel_state = self.selection_state.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if event.button != MouseButton::Left
                    || !phase.bubble()
                    || !bounds.contains(&event.position)
                {
                    return;
                }
                if sel_state.borrow().is_drag_gesture() {
                    return;
                }
                if let Some(url) = Self::link_for_position(&layout, &links, event.position) {
                    cx.stop_propagation();
                    let _ = crate::open_external(&url);
                }
            });
        }
    }
}

/// Wrapper element that captures window-level mouse down/move/up events for a
/// selectable region so dragging works smoothly across child elements, rapid
/// single-frame drags, and even if the cursor leaves the region.
pub struct SelectableRegion {
    child: AnyElement,
    selection_state: Rc<RefCell<TextSelectionState>>,
    focus_handle: FocusHandle,
    entity_id: EntityId,
}

impl SelectableRegion {
    pub fn new(
        child: impl IntoElement,
        selection_state: Rc<RefCell<TextSelectionState>>,
        focus_handle: FocusHandle,
        entity_id: EntityId,
    ) -> Self {
        Self {
            child: child.into_any_element(),
            selection_state,
            focus_handle,
            entity_id,
        }
    }
}

impl IntoElement for SelectableRegion {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SelectableRegion {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let layout_id = self.child.request_layout(window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);

        let entity_id = self.entity_id;

        // Always listen for mouse down / move / up unconditionally so even rapid
        // down -> move -> up sequences within a single frame are never missed.
        window.on_mouse_event({
            let state = self.selection_state.clone();
            let focus = self.focus_handle.clone();
            move |event: &MouseDownEvent, phase, window, cx| {
                if event.button != MouseButton::Left || !phase.bubble() {
                    return;
                }
                if bounds.contains(&event.position) {
                    window.focus(&focus);
                    state
                        .borrow_mut()
                        .begin_selection(event.position, event.click_count);
                    cx.notify(entity_id);
                } else if state.borrow().has_selection() {
                    state.borrow_mut().clear();
                    cx.notify(entity_id);
                }
            }
        });

        window.on_mouse_event({
            let state = self.selection_state.clone();
            move |event: &MouseMoveEvent, phase, _, cx| {
                if !phase.bubble() {
                    return;
                }
                if state.borrow().is_dragging() {
                    state.borrow_mut().update_drag(event.position);
                    cx.notify(entity_id);
                }
            }
        });

        window.on_mouse_event({
            let state = self.selection_state.clone();
            move |event: &MouseUpEvent, phase, _, cx| {
                if event.button != MouseButton::Left || !phase.bubble() {
                    return;
                }
                if state.borrow().is_dragging() {
                    state.borrow_mut().end_drag();
                    cx.notify(entity_id);
                }
            }
        });
    }
}

/// Find the word byte-range containing `offset` (for double-click selection).
pub fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let clamped = offset.min(text.len());
    // Find the character at or immediately before `clamped`.
    let mut target_start = 0;
    let mut target_char = None;
    for (idx, ch) in text.char_indices() {
        if idx <= clamped {
            target_start = idx;
            target_char = Some(ch);
        } else {
            break;
        }
    }
    let Some(ch) = target_char else {
        return 0..0;
    };

    let is_word_char = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '@' | '.' | '+');
    if !is_word_char(ch) {
        return target_start..(target_start + ch.len_utf8());
    }

    let mut start = target_start;
    for (idx, c) in text[..target_start].char_indices().rev() {
        if is_word_char(c) {
            start = idx;
        } else {
            break;
        }
    }
    let mut end = target_start + ch.len_utf8();
    for (rel, c) in text[end..].char_indices() {
        if is_word_char(c) {
            end = target_start + ch.len_utf8() + rel + c.len_utf8();
        } else {
            break;
        }
    }
    start..end
}

/// Directional drag hit-test for a single glyph box `(pos, char_width, line_height)`.
/// Handles all 4 drag directions (top-left→bottom-right, bottom-right→top-left,
/// top-right→bottom-left, bottom-left→top-right) across single or multiple lines.
pub fn char_in_drag_selection(
    pos: Point<Pixels>,
    char_width: Pixels,
    line_height: Pixels,
    anchor: Point<Pixels>,
    head: Point<Pixels>,
) -> bool {
    let char_mid_x = pos.x + char_width.half();
    let char_top = pos.y;
    let char_bottom = pos.y + line_height;

    // Order the two endpoints vertically (top_pt first, bot_pt second).
    let same_line_drag = (anchor.y - head.y).abs() < line_height.half();
    if same_line_drag {
        let drag_y = (anchor.y + head.y).half();
        if drag_y < char_top || drag_y > char_bottom {
            return false;
        }
        let left = anchor.x.min(head.x);
        let right = anchor.x.max(head.x);
        return char_mid_x >= left && char_mid_x <= right;
    }

    let (top_pt, bot_pt) = if anchor.y < head.y {
        (anchor, head)
    } else {
        (head, anchor)
    };

    // Completely above or below the drag vertical span
    if char_bottom <= top_pt.y || char_top >= bot_pt.y {
        return false;
    }

    let on_first_line = top_pt.y >= char_top && top_pt.y < char_bottom;
    let on_last_line = bot_pt.y > char_top && bot_pt.y <= char_bottom;

    if on_first_line && on_last_line {
        let left = top_pt.x.min(bot_pt.x);
        let right = top_pt.x.max(bot_pt.x);
        char_mid_x >= left && char_mid_x <= right
    } else if on_first_line {
        char_mid_x >= top_pt.x
    } else if on_last_line {
        char_mid_x <= bot_pt.x
    } else {
        // Strictly between first and last line
        true
    }
}
