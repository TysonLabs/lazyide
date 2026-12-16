//! One-line picker rows with a selection-following viewport and mouse scrollbar.
use crate::{theme::Theme, util::inside};
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    widgets::{List, ListState, Paragraph},
};

#[derive(Default)]
pub(crate) struct ScrollList {
    state: ListState,
    pub(crate) area: Rect,
    pub(crate) bar: Rect,
    drag_grab: Option<u16>,
}

pub(crate) enum ListMouse {
    Select(usize),
    Activate(usize),
}

impl ScrollList {
    pub(crate) fn offset(&self) -> usize {
        self.state.offset()
    }
    #[cfg(test)]
    pub(crate) fn selected(&self) -> Option<usize> {
        self.state.selected()
    }

    pub(crate) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        list: List<'_>,
        area: Rect,
        count: usize,
        index: usize,
        theme: &Theme,
    ) {
        self.layout(area, count);
        // Preserve upstream's stale-offset clamp after filtering or resizing.
        *self.state.offset_mut() = self
            .offset()
            .min(count.saturating_sub(usize::from(area.height)));
        self.state
            .select((count > 0).then_some(index.min(count.saturating_sub(1))));
        frame.render_stateful_widget(list, self.area, &mut self.state);
        self.render_bar(frame, count, theme);
    }

    /// Wrapped text scrolls by physical lines, independently of a selected row.
    pub(crate) fn render_paragraph(
        &mut self,
        frame: &mut Frame<'_>,
        paragraph: Paragraph<'_>,
        area: Rect,
        offset: u16,
        theme: &Theme,
    ) -> (usize, u16) {
        let mut count = paragraph.line_count(area.width);
        if count > usize::from(area.height) && area.width >= 2 {
            count = paragraph.line_count(area.width - 1);
        }
        self.layout(area, count);
        let max = count.saturating_sub(usize::from(area.height));
        let scroll = offset.min(crate::util::to_u16_saturating(max));
        self.state.select(None);
        *self.state.offset_mut() = usize::from(scroll);
        frame.render_widget(paragraph.scroll((scroll, 0)), self.area);
        self.render_bar(frame, count, theme);
        (count, scroll)
    }

    fn layout(&mut self, area: Rect, count: usize) {
        self.area = area;
        self.bar = Rect::default();
        if count > usize::from(area.height) && area.height > 0 && area.width >= 2 {
            self.area.width -= 1;
            self.bar = Rect::new(self.area.right(), area.y, 1, area.height);
        } else {
            self.drag_grab = None;
        }
    }

    fn render_bar(&self, frame: &mut Frame<'_>, count: usize, theme: &Theme) {
        if self.bar.height > 0 {
            let (start, size) = self.thumb(count);
            for row in 0..self.bar.height {
                let thumb = row >= start && row < start + size;
                frame.render_widget(
                    Paragraph::new(if thumb { "┃" } else { "│" }).style(
                        Style::default()
                            .fg(if thumb { theme.accent } else { theme.fg_muted })
                            .bg(theme.bg_alt),
                    ),
                    Rect::new(self.bar.x, self.bar.y + row, 1, 1),
                );
            }
        }
    }

    fn thumb(&self, count: usize) -> (u16, u16) {
        let h = usize::from(self.bar.height);
        if h == 0 || count == 0 {
            return (0, 0);
        }
        let size = (h * h / count).clamp(1, h);
        let max_offset = count.saturating_sub(h);
        let start = (self.offset().min(max_offset) * (h - size))
            .checked_div(max_offset)
            .unwrap_or(0);
        (start as u16, size as u16)
    }

    // Scrollbar moves select the first visible row, keeping keyboard navigation
    // and live theme previews in sync. A scrollbar never activates an item.
    pub(crate) fn mouse(
        &mut self,
        mouse: MouseEvent,
        count: usize,
        index: usize,
    ) -> Option<ListMouse> {
        if matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left)) {
            self.drag_grab = None;
            return None;
        }
        if count == 0 {
            self.drag_grab = None;
            return None;
        }
        let in_bar = inside(mouse.column, mouse.row, self.bar);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if in_bar => {
                let row = mouse.row - self.bar.y;
                let (start, size) = self.thumb(count);
                if row >= start && row < start + size {
                    self.drag_grab = Some(row - start);
                    return None;
                }
                self.drag_grab = Some(size / 2);
            }
            MouseEventKind::Drag(MouseButton::Left) if self.drag_grab.is_some() => {}
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
                if inside(mouse.column, mouse.row, self.area) || in_bar =>
            {
                let next = if matches!(mouse.kind, MouseEventKind::ScrollDown) {
                    index.saturating_add(1).min(count - 1)
                } else {
                    index.saturating_sub(1)
                };
                return Some(ListMouse::Select(next));
            }
            MouseEventKind::Down(MouseButton::Left)
                if inside(mouse.column, mouse.row, self.area) =>
            {
                let row = self.offset() + usize::from(mouse.row - self.area.y);
                return (row < count).then_some(ListMouse::Activate(row));
            }
            _ => return None,
        }
        let (_, size) = self.thumb(count);
        let travel = self.bar.height.saturating_sub(size);
        let top = mouse
            .row
            .saturating_sub(self.bar.y)
            .saturating_sub(self.drag_grab.unwrap_or(0))
            .min(travel);
        let max_offset = count.saturating_sub(usize::from(self.area.height));
        let offset = if travel == 0 {
            0
        } else {
            (usize::from(top) * max_offset + usize::from(travel) / 2) / usize::from(travel)
        };
        *self.state.offset_mut() = offset;
        Some(ListMouse::Select(offset))
    }
}
