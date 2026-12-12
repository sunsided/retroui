//! Paintbrush: draws pictures in 16 colours.
//!
//! The left button draws and picks the foreground colour, the right button or a long touch picks
//! the background colour. Filled shapes have the foreground colour inside and the background
//! colour as outline, as in the original.

mod picture;

use eframe::egui::{
    ColorImage, CursorIcon, Key, Modifiers, PointerButton, Pos2, Rect, Response, Sense,
    TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

use picture::{BLACK, Color, Picture, Point, WHITE};

use super::{
    MessageBox,
    document::{self, Content, Document},
};
use crate::{
    controls::{Bars, scroll_view},
    icons::Icon,
    menu::{self, Entry, Menu},
    program::{Border, Closing, Layout, Program, Reply, Shell},
    random::Random,
    sprite, theme,
};

/// Width and height of a new picture.
const PICTURE: (i32, i32) = (480, 300);
/// Size of the buttons in the tool box, which has two columns.
const TOOL: Vec2 = vec2(28.0, 26.0);
/// The selectable widths of lines.
const SIZES: [i32; 5] = [1, 2, 3, 5, 8];
/// Height of an entry in the list of line widths.
const SIZE_LINE: f32 = 15.0;
/// Edge length of a colour in the palette, which has two rows.
const SWATCH: f32 = 17.0;

/// The tools in the order of the tool box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    /// Sprays random pixels.
    Airbrush,
    /// Fills an area of one colour.
    Roller,
    /// Draws freehand.
    Brush,
    /// Draws straight lines.
    Line,
    /// Replaces only the foreground colour by the background colour.
    ColorEraser,
    /// Draws freehand in the background colour.
    Eraser,
    /// Draws a box.
    Rectangle,
    /// Draws a filled box.
    FilledRectangle,
    /// Draws an ellipse.
    Ellipse,
    /// Draws a filled ellipse.
    FilledEllipse,
}

impl Tool {
    /// All tools with their names and symbols.
    const ALL: [(Self, &'static str, &'static str); 10] = [
        (
            Self::Airbrush,
            "Airbrush",
            include_str!("../../assets/sprites/tool_airbrush.txt"),
        ),
        (
            Self::Roller,
            "Paint Roller",
            include_str!("../../assets/sprites/tool_roller.txt"),
        ),
        (
            Self::Brush,
            "Brush",
            include_str!("../../assets/sprites/tool_brush.txt"),
        ),
        (
            Self::Line,
            "Line",
            include_str!("../../assets/sprites/tool_line.txt"),
        ),
        (
            Self::ColorEraser,
            "Color Eraser",
            include_str!("../../assets/sprites/tool_color_eraser.txt"),
        ),
        (
            Self::Eraser,
            "Eraser",
            include_str!("../../assets/sprites/tool_eraser.txt"),
        ),
        (
            Self::Rectangle,
            "Box",
            include_str!("../../assets/sprites/tool_box.txt"),
        ),
        (
            Self::FilledRectangle,
            "Filled Box",
            include_str!("../../assets/sprites/tool_filled_box.txt"),
        ),
        (
            Self::Ellipse,
            "Ellipse",
            include_str!("../../assets/sprites/tool_ellipse.txt"),
        ),
        (
            Self::FilledEllipse,
            "Filled Ellipse",
            include_str!("../../assets/sprites/tool_filled_ellipse.txt"),
        ),
    ];
}

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// An entry of the File menu.
    File(document::Action),
    /// Take back the last stroke, or bring it back.
    Undo,
    /// Show the version.
    About,
}

/// The picture with what is needed to find changes.
struct Canvas {
    /// The picture as it is edited.
    current: Picture,
    /// The picture as it is in the file.
    saved: Picture,
    /// The picture before the last stroke.
    undo: Option<Picture>,
    /// Whether the texture shows an older picture.
    outdated: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        let empty = Picture::new(PICTURE.0, PICTURE.1);

        Self {
            current: empty.clone(),
            saved: empty,
            undo: None,
            outdated: true,
        }
    }
}

impl Content for Canvas {
    const EXTENSION: &'static str = "pic";
    const PROGRAM: &'static str = "Paintbrush";

    fn encode(&self) -> String {
        self.current.encode()
    }

    fn decode(&mut self, file: &str) -> Result<(), String> {
        self.current = Picture::decode(file)?;
        self.undo = None;
        self.outdated = true;

        Ok(())
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    fn is_changed(&self) -> bool {
        self.current != self.saved
    }

    fn mark_saved(&mut self) {
        self.saved.clone_from(&self.current);
    }
}

/// A movement with the button held down.
struct Stroke {
    /// The picture before it.
    before: Picture,
    /// Where it started.
    start: Point,
    /// Where it was last.
    last: Point,
}

/// The painting program.
pub struct Paintbrush {
    /// The picture.
    canvas: Canvas,
    /// The file.
    document: Document,
    /// The picture on the graphics card.
    texture: Option<TextureHandle>,
    /// The selected tool.
    tool: Tool,
    /// Width of lines.
    size: i32,
    /// The colour to draw with.
    foreground: Color,
    /// The colour to erase with.
    background: Color,
    /// The current stroke.
    stroke: Option<Stroke>,
    /// Sprays.
    random: Random,
}

impl Default for Paintbrush {
    fn default() -> Self {
        Self {
            canvas: Canvas::default(),
            document: Document::default(),
            texture: None,
            tool: Tool::Brush,
            size: 2,
            foreground: BLACK,
            background: WHITE,
            stroke: None,
            random: Random::from_clock(),
        }
    }
}

impl Paintbrush {
    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 3] {
        [
            Menu {
                title: "&File",
                entries: document::Action::menu(Action::File),
            },
            Menu {
                title: "&Edit",
                entries: vec![
                    Entry::new("&Undo", Action::Undo)
                        .shortcut("Ctrl+Z")
                        .enabled(self.canvas.undo.is_some()),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Paintbrush...", Action::About)],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &Ui) -> Option<Action> {
        ui.input_mut(|input| {
            if input.consume_key(Modifiers::COMMAND, Key::S) {
                Some(Action::File(document::Action::Save))
            } else if input.consume_key(Modifiers::COMMAND, Key::Z) {
                Some(Action::Undo)
            } else {
                None
            }
        })
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, shell: &mut Shell) {
        self.end_stroke();

        match action {
            Action::File(action) => self.document.run(action, &mut self.canvas, shell),
            Action::Undo => {
                if let Some(undo) = &mut self.canvas.undo {
                    std::mem::swap(undo, &mut self.canvas.current);
                    self.canvas.outdated = true;
                }
            }
            Action::About => shell.ask(MessageBox::about("Paintbrush")),
        }
    }

    /// Makes the current stroke the one to undo.
    fn end_stroke(&mut self) {
        if let Some(stroke) = self.stroke.take()
            && stroke.before != self.canvas.current
        {
            self.canvas.undo = Some(stroke.before);
        }
    }

    /// Draws the tool box and selects the tool that is clicked.
    fn show_tools(&mut self, ui: &Ui, origin: Pos2) {
        for (index, (tool, name, symbol)) in Tool::ALL.into_iter().enumerate() {
            let cell = vec2(small(index % 2), small(index / 2)) * TOOL;
            let rect = Rect::from_min_size(origin + cell, TOOL);
            let response = ui.interact(rect, ui.scope_id().with(name), Sense::CLICK);
            let selected = self.tool == tool;
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, name));

            theme::fill(ui.painter(), rect, theme::BLACK);
            let face = Rect::from_min_max(rect.min, rect.max - vec2(1.0, 1.0));
            theme::bevel(ui.painter(), face, 1, selected);
            if selected {
                theme::fill(ui.painter(), face.shrink(1.0), theme::WHITE);
            }
            sprite::paint_centered(ui.painter(), name, symbol, face.center());

            if response.clicked() {
                self.tool = tool;
            }
        }
    }

    /// Draws the list of line widths and selects the one that is clicked.
    fn show_sizes(&mut self, ui: &Ui, origin: Pos2) {
        let size = vec2(2.0 * TOOL.x, SIZE_LINE * small(SIZES.len()) + 4.0);
        let list = Rect::from_min_size(origin, size);
        theme::field(ui.painter(), list);

        for (index, width) in SIZES.into_iter().enumerate() {
            let line = Rect::from_min_size(
                list.min + vec2(1.0, 2.0 + SIZE_LINE * small(index)),
                vec2(list.width() - 2.0, SIZE_LINE),
            );
            let response = ui.interact(line, ui.scope_id().with(("size", width)), Sense::CLICK);
            let selected = self.size == width;
            response.widget_info(|| {
                let label = format!("Line width {width}");
                WidgetInfo::selected(Role::ListItem, true, selected, label)
            });

            let color = if selected {
                theme::fill(ui.painter(), line, theme::NAVY);
                theme::WHITE
            } else {
                theme::BLACK
            };
            let thickness = pixels(width);
            let top = (line.center().y - thickness / 2.0).round();
            let sample = Rect::from_min_size(
                pos2(line.left() + 8.0, top),
                vec2(line.width() - 16.0, thickness),
            );
            theme::fill(ui.painter(), sample, color);

            if response.clicked() {
                self.size = width;
            }
        }
    }

    /// Draws the selected colours and the palette, and selects the colour that is clicked.
    fn show_palette(&mut self, ui: &Ui, origin: Pos2) {
        let selected = Rect::from_min_size(origin, vec2(2.0 * TOOL.x, 2.0 * SWATCH));
        let color = |color: Color| sprite::PALETTE[usize::from(color)];
        theme::fill(ui.painter(), selected, color(self.background));
        theme::outline(ui.painter(), selected, theme::BLACK);
        let inner = selected.shrink2(vec2(14.0, 8.0));
        theme::fill(ui.painter(), inner, color(self.foreground));
        theme::outline(ui.painter(), inner, theme::BLACK);

        for index in 0..16u8 {
            let cell = vec2(f32::from(index % 8), f32::from(index / 8)) * SWATCH;
            let corner = selected.right_top() + vec2(8.0, 0.0) + cell;
            let rect = Rect::from_min_size(corner, Vec2::splat(SWATCH));
            let response = ui.interact(rect, ui.scope_id().with(("color", index)), Sense::CLICK);
            response
                .widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Color {index}")));

            theme::fill(ui.painter(), rect, theme::BLACK);
            theme::fill(
                ui.painter(),
                Rect::from_min_max(rect.min + vec2(1.0, 1.0), rect.max),
                color(index),
            );

            if response.clicked() {
                self.foreground = index;
            } else if response.secondary_clicked() {
                self.background = index;
            }
        }

        let right = selected.right() + 8.0 + 8.0 * SWATCH;
        let frame = Rect::from_min_max(
            pos2(selected.right() + 8.0, selected.top()),
            pos2(right + 1.0, selected.bottom() + 1.0),
        );
        theme::outline(ui.painter(), frame, theme::BLACK);
    }

    /// Draws the picture with scroll bars and lets the tools work on it.
    fn show_picture(&mut self, ui: &mut Ui, rect: Rect) {
        theme::fill(ui.painter(), rect, theme::SHADOW);

        scroll_view(ui, "picture", rect, [Bars::Always, Bars::Always], |ui| {
            let size = vec2(
                pixels(self.canvas.current.width),
                pixels(self.canvas.current.height),
            );
            let (place, response) = ui.allocate_exact_size(size, Sense::CLICK | Sense::DRAG);
            response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Picture"));
            let response = response.on_hover_cursor(CursorIcon::Crosshair);

            self.handle_pointer(ui, &response, place.min);

            let texture = self.update_texture(ui);
            sprite::paint_texture(ui.painter(), &texture, place.min);
        });
    }

    /// Starts, continues and ends strokes.
    fn handle_pointer(&mut self, ui: &Ui, response: &Response, origin: Pos2) {
        let (held, pointer) = ui.input(|input| {
            (
                input.pointer.button_down(PointerButton::Primary),
                input.pointer.interact_pos(),
            )
        });

        let Some(pointer) = pointer.filter(|_| held) else {
            self.end_stroke();
            return;
        };

        let point = to_pixel(pointer - origin);
        let is_new = self.stroke.is_none();

        if is_new {
            let pressed = ui.input(|input| input.pointer.primary_pressed());
            if !pressed || !response.is_pointer_button_down_on() {
                return;
            }

            self.stroke = Some(Stroke {
                before: self.canvas.current.clone(),
                start: point,
                last: point,
            });
        }

        self.apply(point, is_new);

        if self.tool == Tool::Airbrush {
            ui.ctx().request_repaint();
        }
    }

    /// Lets the tool work from where the stroke was last to `point`.
    fn apply(&mut self, point: Point, is_new: bool) {
        let Some(stroke) = &mut self.stroke else {
            return;
        };
        let last = std::mem::replace(&mut stroke.last, point);
        let start = stroke.start;

        // Shapes are drawn again in every frame until the button is released.
        if !is_new && last == point && self.tool != Tool::Airbrush {
            return;
        }

        let (size, color, back) = (self.size, self.foreground, self.background);
        let eraser = 2 * size + 4;
        let picture = &mut self.canvas.current;
        self.canvas.outdated = true;

        match self.tool {
            Tool::Airbrush => picture.spray(point, 4 + 2 * size, color, &mut self.random),
            Tool::Roller if is_new => picture.fill(point, color),
            Tool::Roller => {}
            Tool::Brush => picture.line(last, point, size, color),
            Tool::Eraser => picture.line(last, point, eraser, back),
            Tool::ColorEraser => picture.stroke(last, point, eraser, |picture, pixel| {
                if picture.get(pixel) == Some(color) {
                    picture.set(pixel, back);
                }
            }),
            Tool::Line
            | Tool::Rectangle
            | Tool::FilledRectangle
            | Tool::Ellipse
            | Tool::FilledEllipse => {
                picture.clone_from(&stroke.before);

                match self.tool {
                    Tool::Line => picture.line(start, point, size, color),
                    Tool::Rectangle => picture.rectangle(start, point, size, color, None),
                    Tool::FilledRectangle => {
                        picture.rectangle(start, point, size, back, Some(color));
                    }
                    Tool::Ellipse => picture.ellipse(start, point, size, color, None),
                    _ => picture.ellipse(start, point, size, back, Some(color)),
                }
            }
        }
    }

    /// The texture with the current picture.
    fn update_texture(&mut self, ui: &Ui) -> TextureHandle {
        let canvas = &mut self.canvas;

        if let Some(texture) = self.texture.as_ref().filter(|_| !canvas.outdated) {
            return texture.clone();
        }

        canvas.outdated = false;
        let picture = &canvas.current;
        let size = [picture.width, picture.height].map(|side| usize::try_from(side).unwrap_or(0));
        let colors = picture
            .pixels
            .iter()
            .map(|color| sprite::PALETTE[usize::from(*color)])
            .collect();
        let image = ColorImage::new(size, colors);

        let texture = self.texture.get_or_insert_with(|| {
            ui.ctx()
                .load_texture("picture", ColorImage::default(), TextureOptions::NEAREST)
        });
        texture.set(image, TextureOptions::NEAREST);

        texture.clone()
    }
}

/// Converts a small number of things.
fn small(count: usize) -> f32 {
    f32::from(u8::try_from(count).unwrap_or(u8::MAX))
}

/// Converts a length in pixels of the picture, which is never longer than an `i16`.
fn pixels(length: i32) -> f32 {
    f32::from(i16::try_from(length).unwrap_or(i16::MAX))
}

/// The pixel at a distance from the corner of the picture.
fn to_pixel(distance: Vec2) -> Point {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "positions on the screen are far smaller than an i32"
    )]
    let round = |value: f32| value.floor() as i32;

    (round(distance.x), round(distance.y))
}

impl Program for Paintbrush {
    fn title(&self) -> String {
        self.document.title::<Canvas>()
    }

    fn icon(&self) -> Icon {
        Icon::Paintbrush
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(562.0, 379.0),
            min_client: vec2(220.0, 290.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        let bar = client.with_max_y(client.top() + menu::HEIGHT);
        let mut action = menu::bar(ui, bar, &self.menus(), shell.active);

        if shell.active {
            action = action.or_else(|| Self::shortcut(ui));
        }

        if let Some(action) = action {
            self.run(action, shell);
        }

        let body = client.with_min_y(bar.bottom() + 1.0);
        theme::fill(ui.painter(), body, theme::FACE);

        let tools = body.min + vec2(4.0, 4.0);
        self.show_tools(ui, tools);
        self.show_sizes(ui, tools + vec2(0.0, 5.0 * TOOL.y + 4.0));
        let palette = pos2(tools.x, body.bottom() - 2.0 * SWATCH - 5.0);
        self.show_palette(ui, palette);

        let picture = Rect::from_min_max(
            pos2(tools.x + 2.0 * TOOL.x + 4.0, body.top()),
            pos2(body.right(), palette.y - 4.0),
        );
        theme::fill(ui.painter(), picture, theme::BLACK);
        let picture =
            Rect::from_min_max(picture.min + vec2(1.0, 0.0), picture.max - vec2(0.0, 1.0));
        let mut content = ui.new_child(UiBuilder::new().id_salt("canvas").max_rect(picture));
        self.show_picture(&mut content, picture);
    }

    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
        self.document.on_reply(reply, &mut self.canvas, shell);
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        self.end_stroke();
        self.document.on_close(&mut self.canvas, shell)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests;

    /// A line follows the pointer until the button is released, and can be taken back.
    #[test]
    fn draws_by_pointer() {
        let mut harness = tests::program(Paintbrush::default());
        let line = tests::find(&harness, "Line").center();
        tests::click(&mut harness, line, 1);
        let thin = tests::find(&harness, "Line width 1").center();
        tests::click(&mut harness, thin, 1);
        let red = tests::find(&harness, "Color 9").center();
        tests::click(&mut harness, red, 1);

        let origin = tests::find(&harness, "Picture").min;
        tests::drag(
            &mut harness,
            origin + vec2(10.5, 20.5),
            origin + vec2(60.5, 20.5),
        );
        let canvas = &harness.state().canvas;
        let mut expected = Picture::new(PICTURE.0, PICTURE.1);
        expected.line((10, 20), (60, 20), 1, 9);
        assert_eq!(canvas.current, expected);
        assert!(canvas.is_changed());

        tests::press(&mut harness, Modifiers::COMMAND, Key::Z);
        assert!(!harness.state().canvas.is_changed());
    }
}
