//! Keeps impossible values of loaded programs away from egui.

use eframe::egui::{Pos2, Rect, Vec2, vec2};
use retroui_app::{
    CallError, Image, Layout, MAX_MESSAGE, MAX_METHOD,
    request::{MAX_SOUND, Request, SOUND_RATES},
};

use program_manager::GROUP;

/// No position is further away from the corner of the window than this many pixels.
const FAR: f32 = 1e6;
/// Largest width and height of a window.
const MAX_WINDOW: f32 = 4096.0;
/// Largest scale of a text, which is 512 pixels high then.
const MAX_SCALE: f32 = 32.0;
/// What a line of a list or menu costs, which the desktop has to lay out and name.
const LINE_FUEL: u64 = 2000;
/// What a corner of a polygon or the place of an image costs.
const CORNER_FUEL: u64 = 200;
/// What the frame of a window costs, or an icon.
const FRAME_FUEL: u64 = 20_000;
/// What it costs to define an image, which goes to the graphics card.
const IMAGE_FUEL: u64 = 20_000;
/// What it costs to play a sound, which replaces another one.
const SOUND_FUEL: u64 = 20_000;
/// What it costs to use a file, as the desktop waits for the disk. A message leaves enough for a few.
const FILE_FUEL: u64 = 2_000_000;
/// Longest text of an icon, with room for line breaks.
const MAX_ICON: usize = 32 * 34;
/// Longest title in characters.
const MAX_TITLE: usize = 200;

/// Whether a number is one at all, and not too large.
fn number(value: f32) -> bool {
    value.abs() <= FAR
}

/// The same for both coordinates.
fn position(position: Pos2) -> bool {
    number(position.x) && number(position.y)
}

/// The same for all sides. The size must not be negative.
fn rect(rect: Rect) -> bool {
    position(rect.min) && position(rect.max) && rect.min.x <= rect.max.x && rect.min.y <= rect.max.y
}

/// Whether the desktop can carry out a request. If not, it is ignored, because that also happens
/// to honest programs in very small windows.
pub fn is_valid(request: &Request<'_>) -> bool {
    match request {
        Request::Fill(place, _)
        | Request::Outline(place, _)
        | Request::Clip(Some(place))
        | Request::Bevel { rect: place, .. }
        | Request::Button { rect: place, .. }
        | Request::CheckBox { rect: place, .. }
        | Request::TextField { rect: place, .. }
        | Request::ListBox { rect: place, .. }
        | Request::Icon { rect: place, .. }
        | Request::MinimizedWindow { rect: place, .. }
        | Request::PressedAt(place)
        | Request::DragOutline(place) => rect(*place),
        Request::Window(window) => [window.rect, window.caption, window.client]
            .into_iter()
            .all(rect),
        Request::Area(area) => rect(area.rect),
        Request::TextArea(area) | Request::SharedTextArea(area) => rect(area.rect),
        Request::Line { ends, width, .. } => ends.iter().copied().all(position) && number(*width),
        Request::Polygon(corners, _) | Request::Image { corners, .. } => {
            corners.iter().copied().all(position)
        }
        Request::Circle {
            center,
            radius,
            width,
            ..
        } => position(*center) && (0.0..=FAR).contains(radius) && number(*width),
        Request::Text {
            position: place,
            scale,
            ..
        } => position(*place) && (1.0..=MAX_SCALE).contains(scale) && scale.fract() == 0.0,
        Request::Scroll {
            rect: place,
            content,
            ..
        } => rect(*place) && (0.0..=FAR).contains(&content.x) && (0.0..=FAR).contains(&content.y),
        Request::Play { rate, samples } => SOUND_RATES.contains(rate) && samples.len() <= MAX_SOUND,
        Request::Clip(None)
        | Request::MeasureText(_)
        | Request::DefineImage { .. }
        | Request::MenuBar(_)
        | Request::Pressed(..)
        | Request::Held(_)
        | Request::Events
        | Request::EndWindow
        | Request::Copy(_)
        | Request::RepaintAfter(_)
        | Request::Time
        | Request::Seed
        | Request::Version
        | Request::Find(_)
        | Request::Fork
        | Request::ReserveCall
        | Request::ListFiles(_)
        | Request::ReadFile(_)
        | Request::WriteFile { .. }
        | Request::RemoveFile(_)
        | Request::Resource => true,
    }
}

/// What the parts of a request cost in addition to its bytes. Otherwise a few bytes could keep the
/// desktop busy for long.
pub fn fuel(request: &Request<'_>) -> u64 {
    let (parts, price) = match request {
        Request::ListBox { lines, .. } => (lines.len(), LINE_FUEL),
        Request::MenuBar(menus) => (
            menus.iter().map(|menu| 1 + menu.entries.len()).sum(),
            LINE_FUEL,
        ),
        Request::Polygon(corners, _) | Request::Image { corners, .. } => {
            (corners.len(), CORNER_FUEL)
        }
        Request::Window(_) | Request::MinimizedWindow { .. } | Request::Icon { .. } => {
            (1, FRAME_FUEL)
        }
        Request::DefineImage { .. } => (1, IMAGE_FUEL),
        Request::Play { .. } => (1, SOUND_FUEL),
        Request::ListFiles(_)
        | Request::ReadFile(_)
        | Request::WriteFile { .. }
        | Request::RemoveFile(_)
        | Request::Resource => (1, FILE_FUEL),
        _ => return 0,
    };

    price.saturating_mul(u64::try_from(parts).unwrap_or(u64::MAX))
}

/// A size that a window can have.
pub fn size(size: Vec2) -> Vec2 {
    let limit = |value: f32| {
        if value.is_nan() {
            1.0
        } else {
            value.clamp(1.0, MAX_WINDOW)
        }
    };

    vec2(limit(size.x), limit(size.y))
}

/// The same for the whole description of a window.
pub fn layout(layout: Layout) -> Layout {
    let client = size(layout.client);

    Layout {
        client,
        min_client: size(layout.min_client).min(client),
        ..layout
    }
}

/// A title of sensible length in one line.
pub fn title(mut title: String) -> String {
    title.retain(|letter| !letter.is_control());

    match title.char_indices().nth(MAX_TITLE) {
        Some((end, _)) => title[..end].into(),
        None => title,
    }
}

/// Whether a message is short enough.
pub const fn message(data: &[u8]) -> bool {
    data.len() <= MAX_MESSAGE
}

/// Whether the name of a method and its arguments are short enough.
pub const fn call(method: &str, data: &[u8]) -> bool {
    method.len() <= MAX_METHOD && data.len() <= MAX_MESSAGE
}

/// The result of a call with a sensible length. The caller gets one in any case.
pub fn result(result: Result<Vec<u8>, CallError>) -> Result<Vec<u8>, CallError> {
    match result {
        Ok(data) if data.len() > MAX_MESSAGE => {
            Err(CallError::Refused("The answer is too long.".into()))
        }
        Err(CallError::Refused(reason)) => Err(CallError::Refused(title(reason))),
        result => result,
    }
}

/// Whether a service may have this name.
pub const fn service(name: &str) -> bool {
    name.len() <= MAX_TITLE
}

/// The icon if it has the right size, or else that of a window.
pub fn icon(icon: Image) -> Image {
    let is_square = icon.size() == GROUP.size() && {
        let pixels = icon.pixels();
        pixels.width == 32 && pixels.indices.len() == 32 * 32
    };
    // It could have any number of empty lines, and others get to see it.
    let is_short = String::from(icon.clone()).len() <= MAX_ICON;

    if is_square && is_short { icon } else { GROUP }
}
