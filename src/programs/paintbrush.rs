//! Paintbrush: draws pictures in 16 colours.
//!
//! The left button draws and picks the foreground colour, the right button or a long touch picks
//! the background colour. Filled shapes have the foreground colour inside and the background
//! colour as outline, as in the original.

mod picture;

use retroui_app::{
    Application, Area, Bars, Border, Closing, Color, Cursor, Entry, Image, Interaction, Key,
    Layout, Menu, Modifiers, Pos2, Random, Rect, Reply, Role, Sense, System, Ui, Vec2,
    document::{self, Content, Document},
    pos2, vec2,
};

use picture::{BLACK, Picture, Point, WHITE};

use crate::icons;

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
    const ALL: [(Self, &'static str, Image); 10] = [
        (
            Self::Airbrush,
            "Airbrush",
            Image::new(include_str!("../../assets/sprites/tool_airbrush.txt")),
        ),
        (
            Self::Roller,
            "Paint Roller",
            Image::new(include_str!("../../assets/sprites/tool_roller.txt")),
        ),
        (
            Self::Brush,
            "Brush",
            Image::new(include_str!("../../assets/sprites/tool_brush.txt")),
        ),
        (
            Self::Line,
            "Line",
            Image::new(include_str!("../../assets/sprites/tool_line.txt")),
        ),
        (
            Self::ColorEraser,
            "Color Eraser",
            Image::new(include_str!("../../assets/sprites/tool_color_eraser.txt")),
        ),
        (
            Self::Eraser,
            "Eraser",
            Image::new(include_str!("../../assets/sprites/tool_eraser.txt")),
        ),
        (
            Self::Rectangle,
            "Box",
            Image::new(include_str!("../../assets/sprites/tool_box.txt")),
        ),
        (
            Self::FilledRectangle,
            "Filled Box",
            Image::new(include_str!("../../assets/sprites/tool_filled_box.txt")),
        ),
        (
            Self::Ellipse,
            "Ellipse",
            Image::new(include_str!("../../assets/sprites/tool_ellipse.txt")),
        ),
        (
            Self::FilledEllipse,
            "Filled Ellipse",
            Image::new(include_str!("../../assets/sprites/tool_filled_ellipse.txt")),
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
    /// The selected tool.
    tool: Tool,
    /// Width of lines.
    size: i32,
    /// The colour to draw with.
    foreground: picture::Color,
    /// The colour to erase with.
    background: picture::Color,
    /// The current stroke.
    stroke: Option<Stroke>,
    /// Sprays.
    random: Random,
}

impl Paintbrush {
    /// An empty picture. The airbrush depends on `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            canvas: Canvas::default(),
            document: Document::default(),
            tool: Tool::Brush,
            size: 2,
            foreground: BLACK,
            background: WHITE,
            stroke: None,
            random: Random::new(seed),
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
    fn shortcut(ui: &mut Ui) -> Option<Action> {
        if ui.pressed(Modifiers::COMMAND, Key::Char('S')) {
            Some(Action::File(document::Action::Save))
        } else if ui.pressed(Modifiers::COMMAND, Key::Char('Z')) {
            Some(Action::Undo)
        } else {
            None
        }
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        self.end_stroke();

        match action {
            Action::File(action) => self.document.run(action, &mut self.canvas, system),
            Action::Undo => {
                if let Some(undo) = &mut self.canvas.undo {
                    std::mem::swap(undo, &mut self.canvas.current);
                    self.canvas.outdated = true;
                }
            }
            Action::About => system.about("Paintbrush"),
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
    fn show_tools(&mut self, ui: &mut Ui, origin: Pos2) {
        for (index, (tool, name, symbol)) in Tool::ALL.into_iter().enumerate() {
            let cell = vec2(small(index % 2), small(index / 2)) * TOOL;
            let rect = Rect::from_min_size(origin + cell, TOOL);
            let selected = self.tool == tool;
            let area = Area::button(name, rect, name).selected(selected);
            let clicked = ui.area(area).clicked();

            ui.fill(rect, Color::BLACK);
            let face = Rect::from_min_max(rect.min, rect.max - vec2(1.0, 1.0));
            ui.bevel(face, 1, selected);
            if selected {
                ui.fill(face.shrink(1.0), Color::WHITE);
            }
            ui.centered_image(&symbol, face.center());

            if clicked {
                self.tool = tool;
            }
        }
    }

    /// Draws the list of line widths and selects the one that is clicked.
    fn show_sizes(&mut self, ui: &mut Ui, origin: Pos2) {
        let size = vec2(2.0 * TOOL.x, SIZE_LINE * small(SIZES.len()) + 4.0);
        let list = Rect::from_min_size(origin, size);
        ui.field(list);

        for (index, width) in SIZES.into_iter().enumerate() {
            let line = Rect::from_min_size(
                list.min + vec2(1.0, 2.0 + SIZE_LINE * small(index)),
                vec2(list.width() - 2.0, SIZE_LINE),
            );
            let selected = self.size == width;
            let label = format!("Line width {width}");
            let area = Area::new(("size", width), line, Role::ListItem, &label).selected(selected);
            let clicked = ui.area(area).clicked();

            let color = if selected {
                ui.fill(line, Color::NAVY);
                Color::WHITE
            } else {
                Color::BLACK
            };
            let thickness = pixels(width);
            let top = (line.center().y - thickness / 2.0).round();
            let sample = Rect::from_min_size(
                pos2(line.left() + 8.0, top),
                vec2(line.width() - 16.0, thickness),
            );
            ui.fill(sample, color);

            if clicked {
                self.size = width;
            }
        }
    }

    /// Draws the selected colours and the palette, and selects the colour that is clicked.
    fn show_palette(&mut self, ui: &mut Ui, origin: Pos2) {
        let selected = Rect::from_min_size(origin, vec2(2.0 * TOOL.x, 2.0 * SWATCH));
        let color = |color: picture::Color| Color::PALETTE[usize::from(color)];
        ui.fill(selected, color(self.background));
        ui.outline(selected, Color::BLACK);
        let inner = selected.shrink2(vec2(14.0, 8.0));
        ui.fill(inner, color(self.foreground));
        ui.outline(inner, Color::BLACK);

        for index in 0..16u8 {
            let cell = vec2(f32::from(index % 8), f32::from(index / 8)) * SWATCH;
            let corner = selected.right_top() + vec2(8.0, 0.0) + cell;
            let rect = Rect::from_min_size(corner, Vec2::splat(SWATCH));
            let label = format!("Color {index}");
            let interaction = ui.area(Area::button(("color", index), rect, &label));

            ui.fill(rect, Color::BLACK);
            ui.fill(
                Rect::from_min_max(rect.min + vec2(1.0, 1.0), rect.max),
                color(index),
            );

            if interaction.clicked() {
                self.foreground = index;
            } else if interaction.secondary_clicked {
                self.background = index;
            }
        }

        let right = selected.right() + 8.0 + 8.0 * SWATCH;
        let frame = Rect::from_min_max(
            pos2(selected.right() + 8.0, selected.top()),
            pos2(right + 1.0, selected.bottom() + 1.0),
        );
        ui.outline(frame, Color::BLACK);
    }

    /// Draws the picture with scroll bars and lets the tools work on it.
    fn show_picture(&mut self, ui: &mut Ui, rect: Rect) {
        ui.fill(rect, Color::SHADOW);

        let picture = &self.canvas.current;
        let size = vec2(pixels(picture.width), pixels(picture.height));
        let view = ui.scroll("picture", rect, size, [Bars::Always, Bars::Always]);
        let place = Rect::from_min_size(view.origin, size);

        ui.clip(Some(view.visible));
        let interaction = ui.area(
            Area::new("canvas", place, Role::Canvas, "Picture")
                .sense(Sense::ClickAndDrag)
                .cursor(Cursor::Crosshair),
        );
        self.handle_pointer(ui, interaction, place.min);

        let pixels = || self.canvas.current.to_pixels();
        if std::mem::take(&mut self.canvas.outdated) {
            ui.replace_image("picture", &pixels());
        }
        ui.images("picture", &[place.min], pixels);
        ui.clip(None);
    }

    /// Starts, continues and ends strokes.
    fn handle_pointer(&mut self, ui: &mut Ui, interaction: Interaction, origin: Pos2) {
        let Some(pointer) = ui.pointer().position.filter(|_| ui.pointer().held) else {
            self.end_stroke();
            return;
        };

        let point = to_pixel(pointer - origin);
        let is_new = self.stroke.is_none();

        if is_new {
            if !ui.pointer().pressed || !interaction.held {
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
            ui.repaint_after(0.0);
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

impl Application for Paintbrush {
    fn title(&self) -> String {
        self.document.title::<Canvas>()
    }

    fn icon(&self) -> Image {
        icons::PAINTBRUSH
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(562.0, 379.0),
            min_client: vec2(220.0, 290.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (body, action) = ui.menu_bar(&self.menus());

        if let Some(action) = action.or_else(|| Self::shortcut(ui)) {
            self.run(action, ui);
        }

        ui.fill(body, Color::FACE);

        let tools = body.min + vec2(4.0, 4.0);
        self.show_tools(ui, tools);
        self.show_sizes(ui, tools + vec2(0.0, 5.0 * TOOL.y + 4.0));
        let palette = pos2(tools.x, body.bottom() - 2.0 * SWATCH - 5.0);
        self.show_palette(ui, palette);

        let picture = Rect::from_min_max(
            pos2(tools.x + 2.0 * TOOL.x + 4.0, body.top()),
            pos2(body.right(), palette.y - 4.0),
        );
        ui.fill(picture, Color::BLACK);
        let picture =
            Rect::from_min_max(picture.min + vec2(1.0, 0.0), picture.max - vec2(0.0, 1.0));
        self.show_picture(ui, picture);
    }

    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        self.document.on_reply(reply, &mut self.canvas, system);
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        self.end_stroke();
        self.document.on_close(&mut self.canvas, system)
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Key, Modifiers};

    use super::{Content as _, PICTURE, Paintbrush, Picture, vec2};
    use crate::tests;

    /// A line follows the pointer until the button is released, and can be taken back.
    #[test]
    fn draws_by_pointer() {
        let mut harness = tests::program(Paintbrush::new(1));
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
