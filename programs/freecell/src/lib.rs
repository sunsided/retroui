//! `FreeCell`: a patience game where all cards are visible from the beginning.
#![forbid(unsafe_code)]

pub mod game;
pub mod solver;

use retroui_app::{
    Align2, Application, Area, Border, CallId, Color, Drag, Entry, Handled, Image, Interaction,
    Invocation, Key, Layout, Menu, Method, Modifiers, Peer, Pos2, Random, Rect, Reply, Response,
    Role, Sense, System, Ui, Vec2,
    dialogs::{MessageBox, Prompt},
    vec2,
};
use retroui_cards::{Card, Cascade, SIZE, Suit, paint};

use game::{GAMES, LOST, Source, Table, Target};
use solver::{Position, Verdict};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The table.
const GREEN: Color = Color::rgb(0x00, 0x80, 0x00);
/// Space around the cards.
const MARGIN: f32 = 11.0;
/// Visible part of covered cards, if there is enough room.
const STEP: f32 = 18.0;
/// The same if there is none.
const MIN_STEP: f32 = 6.0;

/// Height of the line at the bottom.
const STATUS: f32 = 24.0;

/// Finds out whether a [`Position`] can be won. Only workers do this.
const SOLVE: Method<Vec<u8>, Verdict> = Method::new("retroui:freecell/worker#solve");

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start any other game.
    New,
    /// Ask for the number of a game.
    Select,
    /// Start the same game again.
    Restart,
    /// Take back the last move.
    Undo,
    /// Close the window.
    Exit,
    /// Explain the rules.
    Controls,
    /// Show the version.
    About,
}

/// What the player was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// Which game to play.
    Number,
    /// Whether to play again after winning.
    Again,
}

/// Cards that follow the pointer.
struct Held {
    /// Where they come from.
    source: Source,
    /// Distance from the corner of the first card to the pointer.
    grip: Vec2,
}

/// A worker that finds out whether the game can be won.
struct Check {
    /// The table it looks at.
    table: Table,
    /// The worker, which does nothing else.
    worker: Peer,
    /// The call that it answers.
    call: CallId,
}

/// The game program.
pub struct FreeCell {
    /// The cards.
    pub table: Table,
    /// Number of the game.
    pub number: u32,
    /// Whether the game can be won from here. `None` until that is known.
    verdict: Option<Verdict>,
    /// Finds out the verdict.
    check: Option<Check>,
    /// The table before each move with its verdict, the last one at the end.
    history: Vec<(Table, Option<Verdict>)>,
    /// The cards that are being moved.
    held: Option<Held>,
    /// The animation after winning.
    cascade: Option<Cascade>,
    /// The question that has no answer yet.
    pub question: Option<Question>,
    /// Chooses the games.
    random: Random,
}

/// Places of the piles. They move together on narrow windows, where cards overlap sideways and
/// still show their ranks.
#[derive(Clone, Copy)]
pub struct Places {
    /// The green area on the screen.
    pub table: Rect,
    /// Distance between the left edges of two columns.
    step: f32,
}

impl Places {
    /// Fits eight columns into `table`.
    #[must_use]
    pub fn new(table: Rect) -> Self {
        let room = table.width() - 2.0 * MARGIN - SIZE.x;

        Self {
            table,
            step: (room / 7.0).floor().max(16.0),
        }
    }

    /// The place of a card in the upper row, above the column with the same index.
    fn top(&self, column: usize) -> Rect {
        let left = MARGIN + times(self.step, column);

        Rect::from_min_size(self.table.min + vec2(left, MARGIN), SIZE)
    }

    /// The place of a free cell.
    #[must_use]
    pub fn cell(&self, index: usize) -> Rect {
        self.top(index)
    }

    /// The place of a foundation.
    #[must_use]
    pub fn foundation(&self, index: usize) -> Rect {
        self.top(index + 4)
    }

    /// The places of all cards in a column. An empty one has a place for the first card.
    #[must_use]
    pub fn column(&self, table: &Table, index: usize) -> Vec<Rect> {
        let count = table.columns[index].len().max(1);
        let first = self.top(index).translate(vec2(0.0, SIZE.y + MARGIN));

        let room = self.table.bottom() - first.bottom() - 4.0;
        let step = (room / times(1.0, (count - 1).max(1)))
            .floor()
            .clamp(MIN_STEP, STEP);

        (0..count)
            .map(|card| first.translate(vec2(0.0, times(step, card))))
            .collect()
    }

    /// The movable cards at a position, and the place of the first one.
    fn source_at(&self, table: &Table, position: Pos2) -> Option<(Source, Rect)> {
        let cells = (0..4).map(|index| (Source::Cell(index), self.cell(index)));
        let columns = (0..8).flat_map(|index| {
            let places = self.column(table, index).into_iter().enumerate();
            places.map(move |(from, place)| (Source::Column(index, from), place))
        });

        // What is drawn last lies on top.
        cells
            .chain(columns)
            .rfind(|(_, place)| place.contains(position))
            .filter(|(source, _)| !table.cards(*source).is_empty())
    }
}

/// `count` times `value`.
fn times(value: f32, count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX)) * value
}

impl FreeCell {
    /// A new game, which depends on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            table: Table::default(),
            number: 0,
            verdict: None,
            check: None,
            history: Vec::new(),
            held: None,
            cascade: None,
            question: None,
            random: Random::new(seed),
        };
        game.deal_any();

        game
    }

    /// Starts the game with this number.
    fn deal(&mut self, number: u32) {
        self.table = Table::deal(number);
        self.number = number;
        self.verdict = None;
        self.history.clear();
        self.held = None;
        self.cascade = None;
    }

    /// Starts any game that can be won.
    fn deal_any(&mut self) {
        let mut number = 0;

        while number == 0 || LOST.contains(&number) {
            let random = self.random.bits() % u64::from(GAMES) + 1;
            number = u32::try_from(random).unwrap_or(GAMES);
        }

        self.deal(number);
    }

    /// Lets a worker find out whether the game can be won, if that is not known. A worker cannot be
    /// interrupted, so each table gets a new one. That also frees its memory.
    fn look_ahead(&mut self, system: &mut System) {
        if let Some(check) = self.check.take_if(|check| check.table != self.table) {
            system.kill(check.worker);
        }

        if self.verdict.is_some() || self.check.is_some() {
            return;
        }

        self.check = self.start_check(system);
        if self.check.is_none() {
            self.verdict = Some(Verdict::Unknown);
        }
    }

    /// Starts a worker for the current table. Returns `None` if that is not possible.
    fn start_check(&self, system: &mut System) -> Option<Check> {
        let worker = system.fork()?;
        let position = Position::from(&self.table).to_bytes();

        let Ok(call) = system.call(&worker, SOLVE, &position) else {
            system.kill(worker);
            return None;
        };

        Some(Check {
            table: self.table.clone(),
            worker,
            call,
        })
    }

    /// What is known about the game.
    fn status(&self) -> &'static str {
        match self.verdict {
            None => "Looking for a solution...",
            Some(Verdict::Winnable) => "This game can be won.",
            Some(Verdict::Lost) if self.history.is_empty() => "This game cannot be won.",
            Some(Verdict::Lost) => "This game can no longer be won.",
            Some(Verdict::Unknown) => "No solution found.",
        }
    }

    /// Draws the line at the bottom.
    fn paint_status(&self, ui: &mut Ui, rect: Rect) {
        let text = self.status();

        ui.fill(rect, Color::FACE);
        ui.hline(rect.min, rect.width(), Color::BLACK);
        ui.area(Area::new("status", rect, Role::Label, text).sense(Sense::Nothing));
        let position = rect.left_center() + vec2(8.0, 0.0);
        ui.text(position, Align2::LEFT_CENTER, text, Color::BLACK);
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 2] {
        let can_undo = !self.history.is_empty() && self.cascade.is_none();

        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::new("&Select...", Action::Select).shortcut("F3"),
                    Entry::new("&Restart", Action::Restart),
                    Entry::separator(),
                    Entry::new("&Undo", Action::Undo)
                        .shortcut("Ctrl+Z")
                        .enabled(can_undo),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new("&About FreeCell...", Action::About),
                ],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &mut Ui) -> Option<Action> {
        [
            (Modifiers::NONE, Key::Function(2), Action::New),
            (Modifiers::NONE, Key::Function(3), Action::Select),
            (Modifiers::COMMAND, Key::Char('Z'), Action::Undo),
        ]
        .into_iter()
        .find_map(|(modifiers, key, action)| ui.pressed(modifiers, key).then_some(action))
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => self.deal_any(),
            Action::Select => {
                self.question = Some(Question::Number);
                let message = format!("Number of the game, from 1 to {GAMES}:");
                system.open(Prompt::new("FreeCell", message, self.number.to_string()));
            }
            Action::Restart => self.deal(self.number),
            Action::Undo => {
                if self.cascade.is_none()
                    && let Some((table, verdict)) = self.history.pop()
                {
                    self.table = table;
                    self.verdict = verdict;
                    self.held = None;
                }
            }
            Action::Exit => system.close(),
            Action::Controls => {
                let lines = [
                    "Bring all cards to the four places at the top right, from ace to king.".into(),
                    "Columns go down in alternating colours. Any card may go to an empty one."
                        .into(),
                    "The four places at the top left hold one card each.".into(),
                    "Double click a card to put it away.".into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about("FreeCell"),
        }
    }

    /// Tries a move. If it is legal, remembers the table before it, and tells if it was the last
    /// possible one.
    fn attempt(&mut self, system: &mut System, play: impl FnOnce(&mut Table) -> bool) {
        let before = self.table.clone();

        if !play(&mut self.table) {
            return;
        }

        self.history.push((before, self.verdict));
        // What is lost stays lost.
        self.verdict = self.verdict.filter(|verdict| *verdict == Verdict::Lost);
        self.table.play_safe();

        if self.table.is_stuck() {
            let lines = [
                "There are no moves left.".into(),
                "Press Ctrl+Z to take back the last one, or F2 for another game.".into(),
            ];
            system.open(MessageBox::inform("FreeCell", &lines));
        }
    }

    /// Puts cards away by double click, and moves them by dragging.
    fn handle_pointer(&mut self, ui: &mut Ui, interaction: Interaction, places: Places) {
        let pointer = ui.pointer();

        if interaction.double_clicked()
            && let Some(position) = interaction.position
            && let Some((source, _)) = places.source_at(&self.table, position)
        {
            self.attempt(ui, |table| table.play_away(source));
        }

        if interaction.drag == Drag::Started
            && let Some(origin) = pointer.origin
        {
            let taken = places.source_at(&self.table, origin);
            self.held = taken.map(|(source, place)| Held {
                source,
                grip: origin - place.min,
            });
        }

        if interaction.drag == Drag::Stopped
            && let Some(held) = self.held.take()
            && let Some(position) = pointer.position
        {
            let dropped = Rect::from_min_size(position - held.grip, SIZE);
            self.attempt(ui, |table| drop_cards(table, held.source, dropped, places));
        }
    }

    /// Draws all piles and the cards that are being dragged.
    fn paint(&self, ui: &mut Ui, places: Places) {
        let table = &self.table;
        let held = self.held.as_ref().map(|held| held.source);

        for (index, cell) in table.cells.iter().enumerate() {
            let card = cell.filter(|_| held != Some(Source::Cell(index)));
            paint_place(ui, places.cell(index), card);
        }

        for (index, pile) in table.foundations.iter().enumerate() {
            paint_place(ui, places.foundation(index), pile.last().copied());
        }

        for (index, column) in table.columns.iter().enumerate() {
            let left = match held {
                Some(Source::Column(from, first)) if from == index => first,
                _ => column.len(),
            };
            let places = places.column(table, index);
            for (card, place) in column.iter().zip(places).take(left) {
                paint(ui, Some(*card), &[place.min]);
            }
        }

        if let Some(held) = &self.held
            && let Some(position) = ui.pointer().position
        {
            let corner = (position - held.grip).round();
            for (index, card) in table.cards(held.source).iter().enumerate() {
                paint(ui, Some(*card), &[corner + vec2(0.0, times(STEP, index))]);
            }
        }
    }

    /// Starts the animation once all cards are home, and asks for another game after it.
    fn show_cascade(&mut self, ui: &mut Ui, interaction: Interaction, places: Places) {
        let now = ui.now();
        let table = places.table;

        let cascade = self.cascade.get_or_insert_with(|| {
            let piles = self.table.foundations.iter();
            let suits: Vec<Suit> = piles.filter_map(|pile| Some(pile.first()?.suit)).collect();
            let place = |index| (places.foundation(index).min - table.min).to_pos2();
            Cascade::new([0, 1, 2, 3].map(|i| (suits[i], place(i))), now, ui.seed())
        });

        let is_running = self.question.is_none() && cascade.advance(now, table.size());
        cascade.paint(ui, table.min);

        if is_running && !interaction.clicked() {
            ui.repaint_after(0.0);
        } else if self.question.is_none() {
            self.question = Some(Question::Again);
            let lines = ["You have won!".into(), "Play again?".into()];
            ui.open(MessageBox::confirm("FreeCell", &lines));
        }
    }
}

/// Puts cards on the pile they overlap most, if the rules allow it.
fn drop_cards(table: &mut Table, source: Source, dropped: Rect, places: Places) -> bool {
    let cells = (0..4).map(|index| (Target::Cell(index), places.cell(index)));
    let foundations = (0..4).map(|index| (Target::Foundation(index), places.foundation(index)));
    let columns = (0..8).filter_map(|index| {
        let place = places.column(table, index).pop()?;
        Some((Target::Column(index), place))
    });
    let mut targets: Vec<_> = cells
        .chain(foundations)
        .chain(columns)
        .map(|(target, place)| (target, place.intersect(dropped)))
        .filter(|(_, overlap)| overlap.is_positive())
        .collect();
    targets.sort_by(|(_, a), (_, b)| b.area().total_cmp(&a.area()));

    targets
        .into_iter()
        .any(|(target, _)| table.play(source, target))
}

/// Draws a place in the upper row with its card, if there is one.
fn paint_place(ui: &mut Ui, place: Rect, card: Option<Card>) {
    match card {
        Some(card) => paint(ui, Some(card), &[place.min]),
        None => ui.outline(place, Color::BLACK),
    }
}

impl Application for FreeCell {
    fn title(&self) -> String {
        format!("FreeCell - Game {}", self.number)
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(640.0, 464.0),
            min_client: vec2(240.0, 304.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());

        if let Some(action) = action.or_else(|| Self::shortcut(ui)) {
            self.run(action, ui);
        }

        let (table, line) = client.split_top_bottom_at_y(client.bottom() - STATUS);
        self.paint_status(ui, line);
        ui.clip(Some(table));
        ui.fill(table, GREEN);

        let places = Places::new(table);
        let area = Area::new("table", table, Role::Group, "Card table").sense(Sense::ClickAndDrag);
        let interaction = ui.area(area);

        if self.table.is_won() {
            self.show_cascade(ui, interaction, places);
            return;
        }

        self.handle_pointer(ui, interaction, places);
        self.paint(ui, places);

        if self.table.is_won() {
            ui.repaint_after(0.0);
        } else {
            self.look_ahead(ui);
        }
    }

    fn on_call(&mut self, call: Invocation, system: &mut System) -> Handled {
        // Everyone can call the window, which must not compute for so long.
        if system.parent().as_ref() != Some(&call.from) {
            return Handled::Unknown;
        }

        let bytes = call.arguments(SOLVE);
        match bytes.and_then(|bytes| Position::from_bytes(&bytes)) {
            Some(position) => SOLVE.answer(&position.solve()),
            None => Handled::Unknown,
        }
    }

    fn on_response(&mut self, response: Response, system: &mut System) {
        let Some(check) = self.check.take_if(|check| check.call == response.id) else {
            return;
        };

        if check.table == self.table {
            // Without an answer, the worker has crashed or was ended.
            self.verdict = Some(response.result(SOLVE).unwrap_or(Verdict::Unknown));
        }
        system.kill(check.worker);
    }

    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        match (self.question.take(), reply) {
            (Some(Question::Number), Reply::Text { text, .. }) => {
                let number = text.trim().parse().ok();
                match number.filter(|number| (1..=GAMES).contains(number)) {
                    Some(number) => self.deal(number),
                    None => system.open(MessageBox::inform(
                        "FreeCell",
                        &["There is no game with this number.".into()],
                    )),
                }
            }
            (Some(Question::Again), Reply::Yes) => self.deal_any(),
            (Some(Question::Again), _) => system.close(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use retroui_app::{
        Host, pos2,
        request::{Answer, Request},
    };

    use super::*;

    /// A desktop that does nothing.
    struct Nothing;

    impl Host for Nothing {
        fn call(&mut self, _request: Request<'_>) -> Answer {
            Answer::Done
        }
    }

    /// What is lost stays lost without another search, and undoing a move knows the old answer.
    #[test]
    fn verdicts_belong_to_tables() {
        let mut host = Nothing;
        let mut system = System::new(&mut host);
        let mut game = FreeCell::new(1);

        for (verdict, next) in [
            (Verdict::Winnable, None),
            (Verdict::Lost, Some(Verdict::Lost)),
        ] {
            game.deal(LOST[0]);
            assert_eq!(game.verdict, None);

            game.verdict = Some(verdict);
            let before = game.status();
            let top = game.table.columns[0].len() - 1;
            game.attempt(&mut system, |table| table.play_away(Source::Column(0, top)));
            assert_eq!(game.verdict, next);
            assert_ne!(game.status(), before);

            game.run(Action::Undo, &mut system);
            assert_eq!(game.verdict, Some(verdict));
            assert_eq!(game.status(), before);
        }
    }

    /// Without workers, nobody knows, and the game does not try again all the time.
    #[test]
    fn there_may_be_no_workers() {
        let mut host = Nothing;
        let mut system = System::new(&mut host);
        let mut game = FreeCell::new(1);

        game.look_ahead(&mut system);
        assert!(game.check.is_none());
        assert_eq!(game.verdict, Some(Verdict::Unknown));
    }

    /// All places of a fresh game are on the table, from a phone to a large window.
    #[test]
    fn piles_fit_on_the_table() {
        let game = Table::deal(1);

        for size in [vec2(240.0, 320.0), vec2(640.0, 420.0), vec2(1600.0, 900.0)] {
            let table = Rect::from_min_size(pos2(30.0, 40.0), size);
            let places = Places::new(table);

            for index in 0..8 {
                for place in places.column(&game, index) {
                    assert!(table.contains_rect(place), "{size}");
                }
            }
            assert!(table.contains_rect(places.foundation(3)), "{size}");
        }
    }
}
