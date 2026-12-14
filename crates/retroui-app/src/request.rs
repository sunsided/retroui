//! The protocol between a program and its [`Host`](crate::Host).
//!
//! Programs do not use this directly, but by the methods of [`Ui`](crate::Ui) and
//! [`System`](crate::System). Everything in here can be serialized, so a program may run
//! anywhere, also outside of the process of its host.
//!
//! All rectangles and positions are relative to the top left corner of the window's contents.
//!
//! A request is for what the desktop can answer at once, and what only concerns the window, the files
//! or the surroundings of the program itself. Whatever involves other windows, other programs or the
//! user is a [`Method`](crate::Method) of the desktop, see [`shell`](crate::shell).

use std::{borrow::Cow, ops::RangeInclusive};

use emath::{Align2, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize, Serializer};

use retroui_wm::{Border, Edge, Grip};

use crate::{Area, CallId, Color, Event, Interaction, Key, Modifiers, Peer};

/// Something a program wants from its host. Carried out at once, in order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Request<'a> {
    /// Fill a rectangle. Answer: [`Answer::Done`].
    Fill(Rect, Color),
    /// Draw a line. Answer: [`Answer::Done`].
    Line {
        /// Both ends.
        ends: [Pos2; 2],
        /// Thickness.
        width: f32,
        /// Colour.
        color: Color,
    },
    /// Fill a convex polygon. Answer: [`Answer::Done`].
    Polygon(Cow<'a, [Pos2]>, Color),
    /// Draw a circle. Answer: [`Answer::Done`].
    Circle {
        /// Centre.
        center: Pos2,
        /// Distance from the centre to the middle of the line.
        radius: f32,
        /// Thickness of the line.
        width: f32,
        /// Colour.
        color: Color,
    },
    /// Draw a text in the system font. Answer: [`Answer::Done`].
    Text {
        /// Where the text is.
        position: Pos2,
        /// Which point of the text is at `position`.
        align: Align2,
        /// Size as a multiple of the usual one.
        scale: f32,
        /// The text.
        text: &'a str,
        /// Colour.
        color: Color,
    },
    /// Measure a text in the system font. Answer: [`Answer::Width`].
    MeasureText(&'a str),
    /// Draw the same image at several places. Answer: [`Answer::Flag`], which is `false` if the
    /// image is unknown and has to be defined first.
    Image {
        /// Identifies the image.
        key: u64,
        /// The top left corners.
        corners: Cow<'a, [Pos2]>,
    },
    /// Define or replace an image, see [`Pixels`](crate::Pixels). Answer: [`Answer::Done`].
    DefineImage {
        /// Identifies the image.
        key: u64,
        /// Number of pixels in a row.
        width: usize,
        /// Indices into the palette.
        #[serde(serialize_with = "as_bytes")]
        pixels: &'a [u8],
    },
    /// Restrict drawing and input to a rectangle, or to the whole window again. Answer:
    /// [`Answer::Done`].
    Clip(Option<Rect>),
    /// Draw the face of a button. Answer: [`Answer::Done`].
    Bevel {
        /// Where it is.
        rect: Rect,
        /// Width of the shadow.
        depth: u8,
        /// Whether it is pushed in.
        pressed: bool,
    },
    /// Draw an outline of one pixel. Answer: [`Answer::Done`].
    Outline(Rect, Color),

    /// Let a part of the window react to the pointer. Answer: [`Answer::Interaction`].
    #[serde(borrow)]
    Area(Area<'a>),
    /// Show a push button. Answer: [`Answer::Interaction`].
    Button {
        /// Identifies it.
        id: u64,
        /// Where it is.
        rect: Rect,
        /// Its text.
        label: &'a str,
        /// Colour of the text.
        color: Color,
    },
    /// Show a check box. Answer: [`Answer::Interaction`].
    CheckBox {
        /// Identifies it.
        id: u64,
        /// Where it is, with its label.
        rect: Rect,
        /// Its text.
        label: &'a str,
        /// Whether it is checked.
        checked: bool,
    },
    /// Show a text field with one line. Answer: [`Answer::Text`] if the text was changed.
    TextField {
        /// Identifies it.
        id: u64,
        /// Where it is.
        rect: Rect,
        /// The text.
        text: &'a str,
    },
    /// Show a text editor. Answer: [`Answer::TextArea`].
    #[serde(borrow)]
    TextArea(TextArea<'a>),
    /// Show a list. Answer: [`Answer::Picked`].
    ListBox {
        /// Identifies it.
        id: u64,
        /// Where it is.
        rect: Rect,
        /// The lines.
        #[serde(borrow)]
        lines: Vec<&'a str>,
        /// The highlighted line.
        selected: Option<usize>,
    },
    /// Show scroll bars. Answer: [`Answer::View`].
    Scroll {
        /// Identifies them.
        id: u64,
        /// Where the scrolled contents and the bars are.
        rect: Rect,
        /// Size of the contents.
        content: Vec2,
        /// When to show the horizontal and the vertical bar.
        bars: [Bars; 2],
    },
    /// Show the menu bar. Answer: [`Answer::Chosen`].
    #[serde(borrow)]
    MenuBar(Vec<Menu<'a>>),
    /// Show an icon above its label. Answer: [`Answer::Interaction`], or [`Answer::Flag`] if the
    /// image has to be defined first.
    Icon {
        /// Identifies it.
        id: u64,
        /// Where it is, with its label.
        rect: Rect,
        /// Identifies the image.
        image: u64,
        /// Its text.
        label: &'a str,
        /// Whether the label is highlighted.
        selected: bool,
    },

    /// Find out where a button of the pointer went down in a rectangle, unless something like a
    /// menu lies above. Answer: [`Answer::Position`].
    PressedAt(Rect),
    /// Show a window that was shrunk to an icon, with its control menu. Answer:
    /// [`Answer::Operations`], or [`Answer::Flag`] if the image has to be defined first.
    MinimizedWindow {
        /// Identifies it.
        id: u64,
        /// Where it is, with its label.
        rect: Rect,
        /// Identifies the image.
        image: u64,
        /// Its text.
        title: &'a str,
        /// Border of the window.
        border: Border,
    },
    /// Show the frame of a window. Until [`Request::EndWindow`], everything is relative to its
    /// client area and stays inside of it. Answer: [`Answer::Operations`].
    #[serde(borrow)]
    Window(Window<'a>),
    /// Go back to the surrounding window. Answer: [`Answer::Done`].
    EndWindow,
    /// Draw the outline of a window that is being dragged. Answer: [`Answer::Done`].
    DragOutline(Rect),

    /// Take a key from the input if it was pressed. Answer: [`Answer::Flag`].
    Pressed(Modifiers, Key),
    /// Find out whether a key is held down. Answer: [`Answer::Flag`].
    Held(Key),
    /// Get everything that came from the keyboard. Answer: [`Answer::Events`].
    Events,
    /// Put a text on the clipboard. Answer: [`Answer::Done`].
    Copy(&'a str),
    /// Draw again after some seconds at the latest. Answer: [`Answer::Done`].
    RepaintAfter(f32),
    /// Get date and time. Answer: [`Answer::Time`].
    Time,
    /// Get an unpredictable number. Answer: [`Answer::Seed`].
    Seed,
    /// Get name and version of the desktop. Answer: [`Answer::Text`].
    Version,
    /// Find the windows that offer a service. Answer: [`Answer::Peers`].
    Find(&'a str),
    /// Start a worker. Answer: [`Answer::Peers`] with the worker alone, or [`Answer::Done`] if
    /// there are none.
    Fork,
    /// Get a number for [`Effect::Call`](crate::abi::Effect::Call). Answer: [`Answer::Call`].
    ReserveCall,
    /// List the files with an extension. Answer: [`Answer::Files`].
    ListFiles(&'a str),
    /// Read a file. Answer: [`Answer::File`].
    ReadFile(&'a str),
    /// Write a file. Answer: [`Answer::Written`].
    WriteFile {
        /// Name of the file.
        name: &'a str,
        /// Its new contents.
        text: &'a str,
    },
    /// Delete a file. Answer: [`Answer::Written`].
    RemoveFile(&'a str),
    /// Get the data that was added to the module, see [`RESOURCE`](crate::abi::RESOURCE). Answer:
    /// [`Answer::Resource`].
    Resource,
    /// The same as [`Request::TextArea`], except that the tabulator leads to other controls, and the
    /// editor does not take the keyboard from them.
    SharedTextArea(TextArea<'a>),
    /// Play a sound instead of the current one. Ignored if the rate is not one of
    /// [`SOUND_RATES`], or there are more than [`MAX_SOUND`] samples. Answer: [`Answer::Done`].
    Play {
        /// Samples per second.
        rate: u32,
        /// One channel, where 128 is silence. Without any, the current sound only stops.
        #[serde(serialize_with = "as_bytes")]
        samples: &'a [u8],
    },
}

/// How many samples per second a sound can have, which all browsers can play.
pub const SOUND_RATES: RangeInclusive<u32> = 8000..=48_000;
/// The largest number of samples of a sound. These are 24 seconds at a rate of 11025.
pub const MAX_SOUND: usize = 256 << 10;

/// What a [`Request`] results in.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Answer {
    /// There is nothing to tell.
    Done,
    /// Yes or no.
    Flag(bool),
    /// A width in pixels.
    Width(f32),
    /// What the pointer does.
    Interaction(Interaction),
    /// A text, if there is one.
    Text(Option<String>),
    /// What happened to a text editor.
    TextArea {
        /// The new text, if it was changed.
        text: Option<String>,
        /// The selected characters, or twice the position of the cursor.
        selection: [usize; 2],
    },
    /// The clicked line of a list.
    Picked(Option<Picked>),
    /// The visible part of scrolled contents.
    View(View),
    /// Indices of the chosen menu and entry.
    Chosen(Option<(usize, usize)>),
    /// What came from the keyboard.
    Events(Vec<Event>),
    /// Date and time.
    Time(LocalTime),
    /// A random number.
    Seed(u64),
    /// A place, if there is one.
    Position(Option<Pos2>),
    /// What the user did to a window.
    Operations(Vec<Operation>),
    /// Windows.
    Peers(Vec<Peer>),
    /// The number for a call, or `None` if there are too many.
    Call(Option<CallId>),
    /// Names of files, or the problem.
    Files(Result<Vec<String>, String>),
    /// The contents of a file if it exists, or the problem.
    File(Result<Option<String>, String>),
    /// Whether a file was written or deleted, or the problem.
    Written(Result<(), String>),
    /// The data of the module if it has some.
    Resource(Option<Vec<u8>>),
}

/// The frame of a window inside of another one.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Window<'a> {
    /// Identifies it.
    pub id: u64,
    /// Text of the title bar.
    pub title: &'a str,
    /// Border style.
    pub border: Border,
    /// Whether it fills the whole area, and then has no border.
    pub maximized: bool,
    /// The whole window.
    pub rect: Rect,
    /// The title bar.
    pub caption: Rect,
    /// The part for the contents.
    pub client: Rect,
    /// Whether it is the active one among its neighbours.
    pub active: bool,
    /// Whether it must not react to the user.
    pub blocked: bool,
    /// The part of the border under the pointer.
    pub hovered: Option<Edge>,
    /// The part of the border where the button went down, while it is held.
    pub pressed: Option<Edge>,
}

/// Something the user did to the frame of a window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Operation {
    /// Show it at its own place, or as before it was minimized.
    Restore,
    /// Shrink it to an icon.
    Minimize,
    /// Fill the area, or go back to the own place.
    ToggleMaximized,
    /// Close it.
    Close,
    /// Open the Task List. Only for windows on the desktop.
    TaskList,
    /// Show where it would land if released now, after the pointer moved this far.
    Drag(Grip, Vec2),
    /// Move it to where the outline is, and what shares the dragged border.
    Drop,
}

/// A title in the menu bar with its drop-down.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Menu<'a> {
    /// Text with an `&` before its mnemonic letter.
    pub title: &'a str,
    /// The drop-down, from top to bottom.
    #[serde(borrow)]
    pub entries: Vec<Entry<'a>>,
}

/// A line of a menu, or a separator if it has no label.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Entry<'a> {
    /// Text with an `&` before its mnemonic letter.
    pub label: &'a str,
    /// Key combination shown at the right edge.
    pub shortcut: &'a str,
    /// Disabled entries are grey and do nothing.
    pub enabled: bool,
    /// Draws a check mark.
    pub checked: bool,
}

/// A text editor with scroll bars. It has the keyboard while the window is active.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TextArea<'a> {
    /// Identifies it.
    pub id: u64,
    /// Where it is.
    pub rect: Rect,
    /// The text.
    pub text: &'a str,
    /// Whether long lines are broken at the border.
    pub wrap: bool,
    /// Whether the text was replaced, so that cursor and undo history start over.
    pub replaced: bool,
    /// Something to do with the selection.
    pub edit: Option<Edit>,
    /// Characters to select and scroll to.
    pub select: Option<[usize; 2]>,
}

/// What can be done with the selection of a [`TextArea`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edit {
    /// Take back the last change.
    Undo,
    /// Move the selection to the clipboard.
    Cut,
    /// Copy the selection to the clipboard.
    Copy,
    /// Insert the clipboard.
    Paste,
    /// Delete the selection, or the character behind the cursor.
    Delete,
    /// Select everything.
    SelectAll,
    /// Replace the selection by a text.
    Insert(String),
}

/// When to show a scroll bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bars {
    /// The content does not scroll in this direction.
    Never,
    /// Only while the content does not fit.
    Auto,
    /// Even if there is nothing to scroll.
    Always,
}

/// The clicked line of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picked {
    /// Its index.
    pub index: usize,
    /// Whether it was a double click, which also confirms a dialog.
    pub confirmed: bool,
}

/// Scrolled contents.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// The part of the window in which they are visible.
    pub visible: Rect,
    /// Where their top left corner is, which may be outside of `visible`.
    pub origin: Pos2,
}

/// Date and time where the user is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalTime {
    /// Year.
    pub year: i16,
    /// Month, from 1 to 12.
    pub month: u8,
    /// Day, from 1 to 31.
    pub day: u8,
    /// Hour, from 0 to 23.
    pub hour: u8,
    /// Minute, from 0 to 59.
    pub minute: u8,
    /// Second, from 0 to 59.
    pub second: u8,
    /// Millisecond, from 0 to 999.
    pub millisecond: u16,
}

impl LocalTime {
    /// The date as `2026-12-31`.
    #[must_use]
    pub fn date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// The time as `23:59`.
    #[must_use]
    pub fn minutes(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// The time as `23:59:59`.
    #[must_use]
    pub fn seconds(&self) -> String {
        format!("{}:{:02}", self.minutes(), self.second)
    }
}

/// Encodes bytes all at once. Serde would go through them one by one, which modules do slowly. The
/// result is the same.
fn as_bytes<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_bytes(bytes)
}
