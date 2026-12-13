//! Colours, fonts and the bevelled primitives of the Windows 3.1 default scheme.
//!
//! All coordinates are whole UI pixels. Lines are drawn as filled rectangles, because those
//! cover exactly the pixels they name.

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Id, Painter, Pos2, Rect, Response, Sense, Shadow, Stroke, Ui, WidgetInfo, pos2, vec2,
};

/// Button faces, window frames and the desktop: the system grey.
pub const FACE: Color32 = Color32::from_rgb(0xC0, 0xC0, 0xC0);
/// The dark side of bevels, and disabled text.
pub const SHADOW: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
/// The active title bar and every selection.
pub const NAVY: Color32 = Color32::from_rgb(0x00, 0x00, 0x80);
/// Text and outlines.
pub const BLACK: Color32 = Color32::BLACK;
/// Window backgrounds and highlights.
pub const WHITE: Color32 = Color32::WHITE;

/// Native size of the bold system font, in pixels. Only whole multiples stay crisp.
pub const SYSTEM_SIZE: f32 = 16.0;
/// Native size of the small sans serif font, in pixels.
const SANS_SIZE: f32 = 13.0;

/// The bold font of titles, menus and dialogs.
pub fn system_font() -> FontId {
    FontId::new(SYSTEM_SIZE, FontFamily::Proportional)
}

/// The light font of icon labels.
pub fn sans_font() -> FontId {
    FontId::new(SANS_SIZE, FontFamily::Name("sans".into()))
}

/// Configures fonts, style and anti-aliasing for hard-edged pixels.
pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.options_mut(|options| {
        options.zoom_with_keyboard = false;
        // The default of Windows, in seconds.
        options.input_options.max_double_click_delay = 0.5;
    });
    ctx.tessellation_options_mut(|options| options.feathering = false);

    ctx.all_styles_mut(|style| {
        style.animation_time = 0.0;
        style.override_font_id = Some(system_font());
        style.spacing.scroll = egui::style::ScrollStyle::solid();

        let visuals = &mut style.visuals;
        visuals.text_options.font_hinting = false;
        visuals.text_options.subpixel_binning = false;
        visuals.override_text_color = Some(BLACK);
        visuals.panel_fill = FACE;
        visuals.window_fill = WHITE;
        visuals.extreme_bg_color = WHITE;
        visuals.window_shadow = Shadow::NONE;
        visuals.popup_shadow = Shadow::NONE;
        visuals.selection.bg_fill = NAVY;
        visuals.selection.stroke = Stroke::new(1.0, WHITE);
        visuals.text_cursor.stroke = Stroke::new(1.0, BLACK);

        let widgets = &mut visuals.widgets;
        for state in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            state.corner_radius = CornerRadius::ZERO;
            state.bg_fill = FACE;
            state.weak_bg_fill = FACE;
            state.bg_stroke = Stroke::new(1.0, BLACK);
            state.fg_stroke = Stroke::new(1.0, BLACK);
            state.expansion = 0.0;
        }
    });
}

/// The two traced bitmap fonts, see `tools/trace_fonts.py`, and GNU Unifont for other scripts.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let system = FontData::from_static(include_bytes!("../assets/RetroSystem.ttf"));
    let sans = FontData::from_static(include_bytes!("../assets/RetroSans.ttf"));
    fonts.font_data.insert("system".into(), Arc::new(system));
    fonts.font_data.insert("sans".into(), Arc::new(sans));

    // Everything the bitmap fonts do not have, see `assets/unifont`.
    let unifont = FontData::from_static(include_bytes!("../assets/unifont/unifont.otf"));
    let emoji = FontData::from_static(include_bytes!("../assets/unifont/emoji.otf"));
    fonts.font_data.insert("unifont".into(), Arc::new(unifont));
    fonts.font_data.insert("emoji".into(), Arc::new(emoji));

    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let names = ["system", "unifont", "emoji"].map(String::from);
        fonts.families.insert(family, names.into());
    }

    fonts
        .families
        .insert(FontFamily::Name("sans".into()), vec!["sans".into()]);

    fonts
}

/// Fills `rect` without any anti-aliasing.
pub fn fill(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_filled(rect, CornerRadius::ZERO, color);
}

/// Draws a one pixel line from `from` to the right, `length` pixels long.
pub fn hline(painter: &Painter, from: Pos2, length: f32, color: Color32) {
    fill(painter, Rect::from_min_size(from, vec2(length, 1.0)), color);
}

/// Draws a one pixel line from `from` downwards, `length` pixels long.
pub fn vline(painter: &Painter, from: Pos2, length: f32, color: Color32) {
    fill(painter, Rect::from_min_size(from, vec2(1.0, length)), color);
}

/// Draws a one pixel outline just inside `rect`.
pub fn outline(painter: &Painter, rect: Rect, color: Color32) {
    hline(painter, rect.min, rect.width(), color);
    hline(
        painter,
        pos2(rect.left(), rect.bottom() - 1.0),
        rect.width(),
        color,
    );
    vline(painter, rect.min, rect.height(), color);
    vline(
        painter,
        pos2(rect.right() - 1.0, rect.top()),
        rect.height(),
        color,
    );
}

/// Draws a button face. A raised one casts a shadow `depth` pixels wide.
pub fn bevel(painter: &Painter, rect: Rect, depth: u8, pressed: bool) {
    fill(painter, rect, FACE);

    if pressed {
        hline(painter, rect.min, rect.width(), SHADOW);
        vline(painter, rect.min, rect.height(), SHADOW);
        return;
    }

    hline(painter, rect.min, rect.width(), WHITE);
    vline(painter, rect.min, rect.height(), WHITE);

    // Each shadow line is one pixel shorter than the last, which mitres the corners.
    for inset in (0..depth).map(f32::from) {
        let corner = rect.max - vec2(inset + 1.0, inset + 1.0);
        let (width, height) = (rect.width() - inset, rect.height() - inset);
        hline(
            painter,
            pos2(rect.left() + inset, corner.y),
            width - inset,
            SHADOW,
        );
        vline(
            painter,
            pos2(corner.x, rect.top() + inset),
            height - inset,
            SHADOW,
        );
    }
}

/// Draws a sunken white field, such as a text box or a list.
pub fn field(painter: &Painter, rect: Rect) {
    fill(painter, rect, WHITE);
    outline(painter, rect, BLACK);
}

/// A push button with a black outline that leaves out the corner pixels.
///
/// A click does not give it the keyboard: programs map keys themselves, so Enter must not press
/// whatever was clicked last.
///
/// While the window is `active`, the tabulator reaches it, and then Enter and the space bar press it.
pub fn push_button(
    ui: &Ui,
    id: Id,
    rect: Rect,
    label: &str,
    color: Color32,
    active: bool,
) -> Response {
    let response = focusable(ui, id, rect, active);
    response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));

    let pressed = response.is_pointer_button_down_on() && response.contains_pointer();
    let painter = ui.painter();
    fill(painter, rect.shrink2(vec2(1.0, 0.0)), BLACK);
    fill(painter, rect.shrink2(vec2(0.0, 1.0)), BLACK);
    bevel(painter, rect.shrink(1.0), 2, pressed);

    let offset = if pressed { 1.0 } else { 0.0 };
    painter.text(
        rect.center() + vec2(offset, offset),
        Align2::CENTER_CENTER,
        label,
        system_font(),
        color,
    );

    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(focused_button(), id));
        focus_outline(painter, rect.shrink(5.0).translate(vec2(offset, offset)));
    }

    response
}

/// Where the button that last had the keyboard is kept in egui's memory.
fn focused_button() -> Id {
    Id::unique("retro-focused-button")
}

/// Whether a push button has the keyboard.
pub fn is_button_focused(ctx: &Context) -> bool {
    let button = ctx.data(|data| data.get_temp::<Id>(focused_button()));

    button.is_some() && ctx.memory(egui::Memory::focused) == button
}

/// Lets something react to clicks, and to the keyboard while its window is `active`.
pub fn focusable(ui: &Ui, id: Id, rect: Rect, active: bool) -> Response {
    if active {
        return ui.interact(rect, id, Sense::click());
    }

    // Otherwise Enter would still press it behind the active window.
    ui.memory_mut(|memory| memory.surrender_focus(id));

    ui.interact(rect, id, Sense::CLICK)
}

/// Draws the dotted line around what has the keyboard.
pub fn focus_outline(painter: &Painter, rect: Rect) {
    let dots = |length: f32| {
        std::iter::successors(Some(0.0_f32), |step| Some(step + 2.0))
            .take_while(move |step| *step < length)
    };
    let dot = |x, y| hline(painter, pos2(x, y), 1.0, BLACK);

    for x in dots(rect.width()) {
        dot(rect.left() + x, rect.top());
        dot(rect.left() + x, rect.bottom() - 1.0);
    }

    for y in dots(rect.height()) {
        dot(rect.left(), rect.top() + y);
        dot(rect.right() - 1.0, rect.top() + y);
    }
}
