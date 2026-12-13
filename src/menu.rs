//! Menu bars and drop-down menus.
//!
//! At most one menu is open at a time, so the open menu lives in egui's temporary memory
//! rather than in every window. Menus work by click, by press-drag-release and by keyboard:
//! Alt plus the underlined letter opens one, the arrows, Enter, Escape and letters drive it.

use eframe::egui::{
    self, Align2, Area, Color32, Context, Event, Id, Key, Modifiers, Order, Pos2, Rect, Sense, Ui,
    WidgetInfo, pos2, vec2,
};

use crate::theme;

/// Height of a menu bar without the line below it, and of one menu entry.
pub const HEIGHT: f32 = 18.0;
/// Height of a separator entry.
const SEPARATOR_HEIGHT: f32 = 7.0;
/// Space on both sides of a title in the bar.
const PADDING: f32 = 8.0;
/// Column left of the entry labels that holds the check mark.
const CHECK_COLUMN: f32 = 18.0;

/// One line of a drop-down menu.
pub struct Entry<'a, A> {
    /// Text with an `&` before its mnemonic letter.
    label: &'a str,
    /// Key combination shown at the right edge. The owner of the menu handles it.
    shortcut: &'a str,
    /// Disabled entries are grey and do nothing.
    enabled: bool,
    /// Draws a check mark.
    checked: bool,
    /// What choosing the entry means, or `None` for a separator line.
    action: Option<A>,
}

impl<'a, A> Entry<'a, A> {
    /// An enabled entry.
    pub const fn new(label: &'a str, action: A) -> Self {
        Self {
            label,
            shortcut: "",
            enabled: true,
            checked: false,
            action: Some(action),
        }
    }

    /// A horizontal line between groups of entries.
    pub const fn separator() -> Self {
        Self {
            label: "",
            shortcut: "",
            enabled: false,
            checked: false,
            action: None,
        }
    }

    /// Shows a key combination next to the label.
    pub const fn shortcut(mut self, shortcut: &'a str) -> Self {
        self.shortcut = shortcut;
        self
    }

    /// Greys the entry out unless `enabled`.
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Puts a check mark in front of the label if `checked`.
    pub const fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Height of the entry in the drop-down.
    const fn height(&self) -> f32 {
        if self.action.is_some() {
            HEIGHT
        } else {
            SEPARATOR_HEIGHT
        }
    }
}

/// A title in the menu bar with its drop-down.
pub struct Menu<'a, A> {
    /// Text with an `&` before its mnemonic letter.
    pub title: &'a str,
    /// The drop-down, from top to bottom.
    pub entries: Vec<Entry<'a, A>>,
}

/// The menu that is currently open.
#[derive(Clone, Copy)]
struct Open {
    /// The menu bar or control box it belongs to.
    owner: Id,
    /// Position in the menu bar.
    menu: usize,
    /// The entry under the pointer or chosen by arrow keys.
    highlight: Option<usize>,
    /// The pass of egui in which it was opened or last shown.
    shown: u64,
}

/// Where [`Open`] is kept in egui's memory.
fn state_id() -> Id {
    Id::unique("retro-open-menu")
}

/// The open menu, if any. One that was not shown any more is gone with its window, or because the
/// program has other menus now.
fn state(ctx: &Context) -> Option<Open> {
    let open: Open = ctx.data(|data| data.get_temp(state_id()))?;

    (open.shown + 1 >= ctx.cumulative_pass_nr()).then_some(open)
}

/// Opens or replaces the menu and redraws.
fn set_state(ctx: &Context, open: Open) {
    ctx.data_mut(|data| data.insert_temp(state_id(), open));
    ctx.request_repaint();
}

/// Closes whichever menu is open.
pub fn close(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Open>(state_id()));
    ctx.request_repaint();
}

/// Whether any menu is open. Programs must then leave the keyboard alone.
pub fn is_open(ctx: &Context) -> bool {
    state(ctx).is_some()
}

/// Whether the single menu of `owner` is open.
pub fn is_open_for(ctx: &Context, owner: Id) -> bool {
    state(ctx).is_some_and(|open| open.owner == owner)
}

/// Opens the single menu of `owner`, or closes it if it is open already.
pub fn toggle(ctx: &Context, owner: Id, menu: usize) {
    if state(ctx).is_some_and(|open| open.owner == owner && open.menu == menu) {
        close(ctx);
    } else {
        set_state(
            ctx,
            Open {
                owner,
                menu,
                highlight: None,
                shown: ctx.cumulative_pass_nr(),
            },
        );
    }
}

/// Splits an `&` label into the plain text and the byte offset of the mnemonic letter.
fn parse_label(label: &str) -> (String, Option<usize>) {
    (label.replacen('&', "", 1), label.find('&'))
}

/// The key that stands for the mnemonic letter of `label`.
fn mnemonic(label: &str) -> Option<Key> {
    let (text, offset) = parse_label(label);
    let letter = text[offset?..].chars().next()?;

    Key::from_name(&letter.to_ascii_uppercase().to_string())
}

/// Draws a label with its mnemonic underlined, vertically centred in `rect`.
fn paint_label(ui: &Ui, rect: Rect, label: &str, color: Color32) {
    let (text, offset) = parse_label(label);
    let painter = ui.painter();
    let measure = |text: &str| {
        painter
            .layout_no_wrap(text.to_owned(), theme::system_font(), color)
            .size()
            .x
            .round()
    };

    let position = pos2(rect.left(), rect.top() + 1.0);

    if let Some(offset) = offset {
        let start = measure(&text[..offset]);
        let letter = text[offset..].chars().next().map_or(0, char::len_utf8);
        let width = measure(&text[offset..offset + letter]);
        let underline = pos2(position.x + start, position.y + 14.0);
        theme::hline(painter, underline, width - 1.0, color);
    }

    painter.text(
        position,
        Align2::LEFT_TOP,
        text,
        theme::system_font(),
        color,
    );
}

/// Width of `label` in the system font, without its `&`.
fn label_width(ui: &Ui, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(parse_label(label).0, theme::system_font(), theme::BLACK)
        .size()
        .x
        .round()
}

/// Draws a menu bar into `rect` and returns the action of the chosen entry.
///
/// Only the bar of the active window reacts. A press activates a window first, unless that waits
/// for a dialog.
pub fn bar<A: Copy>(ui: &Ui, rect: Rect, menus: &[Menu<'_, A>], active: bool) -> Option<A> {
    let owner = ui.scope_id().with("menu-bar");
    theme::fill(ui.painter(), rect, theme::WHITE);
    theme::hline(ui.painter(), rect.left_bottom(), rect.width(), theme::BLACK);

    if active {
        bar_keys(ui, owner, menus);
    }

    let mut left = rect.left();
    let mut chosen = None;

    for (index, menu) in menus.iter().enumerate() {
        let width = label_width(ui, menu.title) + 2.0 * PADDING;
        let title = Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()));
        left += width;

        bar_title(ui, owner, index, title, menu.title, active);

        let anchor = (Align2::LEFT_TOP, title.left_bottom());
        chosen = chosen.or(popup(ui, owner, index, anchor, rect, &menu.entries));
    }

    chosen
}

/// Opens menus by Alt plus letter and moves between open ones with the arrow keys.
fn bar_keys<A>(ui: &Ui, owner: Id, menus: &[Menu<'_, A>]) {
    if menus.is_empty() {
        return;
    }

    for (index, menu) in menus.iter().enumerate() {
        let pressed = mnemonic(menu.title)
            .is_some_and(|key| ui.input_mut(|input| input.consume_key(Modifiers::ALT, key)));

        if pressed {
            toggle(ui.ctx(), owner, index);
        }
    }

    let Some(open) = state(ui.ctx()).filter(|open| open.owner == owner) else {
        return;
    };

    let step = ui.input_mut(|input| {
        if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
            1
        } else if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
            menus.len() - 1
        } else {
            0
        }
    });

    if step > 0 {
        toggle(ui.ctx(), owner, (open.menu + step) % menus.len());
    }
}

/// Draws one title of the bar and opens its menu when pressed.
fn bar_title(ui: &Ui, owner: Id, index: usize, rect: Rect, label: &str, active: bool) {
    let response = ui.interact(rect, owner.with(index), Sense::CLICK);
    response.widget_info(|| {
        WidgetInfo::labeled(egui::accesskit::Role::MenuItem, true, parse_label(label).0)
    });

    let hovered = active && ui.rect_contains_pointer(rect);
    let pressed = hovered && ui.input(|input| input.pointer.primary_pressed());
    // Assistive technology clicks without moving the pointer.
    let invoked = response.clicked() && !ui.input(|input| input.pointer.any_released());
    let open = state(ui.ctx()).filter(|open| open.owner == owner);

    if pressed || invoked || (hovered && open.is_some_and(|open| open.menu != index)) {
        toggle(ui.ctx(), owner, index);
    }

    let is_open = state(ui.ctx()).is_some_and(|open| open.owner == owner && open.menu == index);
    let color = if is_open {
        theme::fill(ui.painter(), rect, theme::NAVY);
        theme::WHITE
    } else {
        theme::BLACK
    };

    paint_label(ui, rect.shrink2(vec2(PADDING, 0.0)), label, color);
}

/// Shows the drop-down `menu` of `owner` if it is open, with its corner `pivot` at `anchor`.
///
/// A press outside of the drop-down and of `keep` closes it. Returns the chosen action.
pub fn popup<A: Copy>(
    ui: &Ui,
    owner: Id,
    menu: usize,
    (pivot, anchor): (Align2, Pos2),
    keep: Rect,
    entries: &[Entry<'_, A>],
) -> Option<A> {
    let mut open = state(ui.ctx()).filter(|open| open.owner == owner && open.menu == menu)?;
    let mut chosen = popup_keys(ui, &mut open, entries);

    let widest =
        |width: &dyn Fn(&Entry<'_, A>) -> f32| entries.iter().map(width).fold(0.0, f32::max);
    let labels = widest(&|entry| label_width(ui, entry.label));
    let shortcuts = widest(&|entry| label_width(ui, entry.shortcut));
    let gap = if shortcuts > 0.0 { 24.0 } else { 12.0 };
    let size = vec2(
        CHECK_COLUMN + labels + gap + shortcuts + 10.0,
        entries.iter().map(Entry::height).sum::<f32>() + 2.0,
    );

    let area = Area::new(owner.with("popup"))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(anchor)
        .default_size(size)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            theme::field(ui.painter(), rect);

            let mut top = rect.top() + 1.0;
            for (index, entry) in entries.iter().enumerate() {
                let line = Rect::from_min_size(
                    pos2(rect.left() + 1.0, top),
                    vec2(rect.width() - 2.0, entry.height()),
                );
                top = line.bottom();

                if popup_entry(ui, owner, index, line, entry, &mut open) {
                    chosen = entry.action;
                }
            }
        });

    let pressed_outside = ui.input(|input| {
        input.pointer.any_pressed()
            && input.pointer.interact_pos().is_some_and(|position| {
                !area.response.rect.contains(position) && !keep.contains(position)
            })
    });
    let escaped = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));

    if chosen.is_some() || pressed_outside || escaped {
        close(ui.ctx());
    } else {
        open.shown = ui.ctx().cumulative_pass_nr();
        set_state_quietly(ui.ctx(), open);
    }

    chosen
}

/// Remembers the highlight without asking for another frame.
fn set_state_quietly(ctx: &Context, open: Open) {
    ctx.data_mut(|data| data.insert_temp(state_id(), open));
}

/// Moves the highlight with the arrow keys. Returns the action chosen by Enter or a letter.
fn popup_keys<A: Copy>(ui: &Ui, open: &mut Open, entries: &[Entry<'_, A>]) -> Option<A> {
    // Whatever is typed is meant for the menu, not for a text field behind it.
    ui.input_mut(|input| {
        input
            .events
            .retain(|event| !matches!(event, Event::Text(_)));
    });

    let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    let count = entries.len();
    let usable = |index: &usize| entries[*index].enabled;
    // The program may have fewer entries than in the last frame.
    open.highlight = open.highlight.filter(|index| *index < count);

    if pressed(Key::ArrowDown) {
        let start = open.highlight.map_or(0, |index| index + 1);
        open.highlight = (start..start + count).map(|i| i % count).find(usable);
    }

    if pressed(Key::ArrowUp) {
        let start = open.highlight.unwrap_or(0) + count;
        open.highlight = (start - count..start).rev().map(|i| i % count).find(usable);
    }

    if pressed(Key::Enter) {
        return open
            .highlight
            .filter(usable)
            .and_then(|index| entries[index].action);
    }

    entries
        .iter()
        .filter(|entry| entry.enabled)
        .find(|entry| mnemonic(entry.label).is_some_and(pressed))
        .and_then(|entry| entry.action)
}

/// Draws one entry and returns whether it was chosen.
fn popup_entry<A>(
    ui: &Ui,
    owner: Id,
    index: usize,
    rect: Rect,
    entry: &Entry<'_, A>,
    open: &mut Open,
) -> bool {
    if entry.action.is_none() {
        let line = pos2(rect.left(), rect.center().y.floor());
        theme::hline(ui.painter(), line, rect.width(), theme::BLACK);
        return false;
    }

    let response = ui.interact(rect, owner.with(("entry", index)), Sense::CLICK);
    response.widget_info(|| {
        WidgetInfo::selected(
            egui::accesskit::Role::MenuItem,
            entry.enabled,
            entry.checked,
            parse_label(entry.label).0,
        )
    });

    let hovered = ui.rect_contains_pointer(rect);
    if hovered && ui.input(|input| input.pointer.is_moving() || input.pointer.any_down()) {
        open.highlight = entry.enabled.then_some(index);
    }

    paint_entry(ui, rect, entry, open.highlight == Some(index));

    // The release may end a drag that started on the menu title, which is no click to egui.
    let released = hovered && ui.input(|input| input.pointer.primary_released());

    entry.enabled && (released || response.clicked())
}

/// Draws background, check mark, label and shortcut of one entry.
fn paint_entry<A>(ui: &Ui, rect: Rect, entry: &Entry<'_, A>, highlighted: bool) {
    let painter = ui.painter();

    if highlighted {
        theme::fill(painter, rect, theme::NAVY);
    }

    let color = match (entry.enabled, highlighted) {
        (false, _) => theme::SHADOW,
        (true, true) => theme::WHITE,
        (true, false) => theme::BLACK,
    };

    if entry.checked {
        paint_check_mark(ui, rect.left_top() + vec2(5.0, 5.0), color);
    }

    let label = rect.with_min_x(rect.left() + CHECK_COLUMN);
    paint_label(ui, label, entry.label, color);
    painter.text(
        pos2(rect.right() - 8.0, rect.top() + 1.0),
        Align2::RIGHT_TOP,
        entry.shortcut,
        theme::system_font(),
        color,
    );
}

/// Draws a 7×7 pixel check mark with its top left corner at `origin`.
fn paint_check_mark(ui: &Ui, origin: Pos2, color: Color32) {
    for (x, y) in [
        (0.0, 2.0),
        (1.0, 3.0),
        (2.0, 4.0),
        (3.0, 3.0),
        (4.0, 2.0),
        (5.0, 1.0),
        (6.0, 0.0),
    ] {
        theme::vline(ui.painter(), origin + vec2(x, y), 3.0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mnemonic is the letter after the ampersand, wherever it stands.
    #[test]
    fn mnemonics_follow_the_ampersand() {
        assert_eq!(mnemonic("&File"), Some(Key::F));
        assert_eq!(mnemonic("E&xit retroui..."), Some(Key::X));
        assert_eq!(mnemonic("Plain"), None);
        assert_eq!(parse_label("E&xit"), ("Exit".to_owned(), Some(1)));
    }
}
