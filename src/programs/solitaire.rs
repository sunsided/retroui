//! Solitaire: Klondike with cards that can be dragged.

mod cards;
mod cascade;
mod game;

use eframe::egui::{
    Color32, Key, Modifiers, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role, vec2,
};

use cascade::Cascade;
use game::{Card, Source, Suit, Table, Target};

use super::MessageBox;
use crate::{
    icons::Icon,
    menu::{self, Entry, Menu},
    program::{Border, Command, Layout, Program, Reply, Shell},
    random::Random,
    sprite, theme,
};

/// The table.
const GREEN: Color32 = Color32::from_rgb(0x00, 0x80, 0x00);
/// Symbols on the table.
const LIGHT_GREEN: Color32 = Color32::from_rgb(0x00, 0xFF, 0x00);
/// Space around the cards.
const MARGIN: f32 = 11.0;
/// Visible part of covered cards that are face down.
const HIDDEN_STEP: f32 = 4.0;
/// Visible part of covered cards that are face up, if there is enough room.
const SHOWN_STEP: f32 = 18.0;
/// The same if there is none.
const MIN_SHOWN_STEP: f32 = 6.0;
/// Visible part of covered cards on the waste.
const WASTE_STEP: f32 = 14.0;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    Deal,
    /// Take back the last move.
    Undo,
    /// Turn over this many cards at once.
    Draw(usize),
    /// Close the window.
    Exit,
    /// Show the version.
    About,
}

/// Cards that follow the pointer.
struct Drag {
    /// Where they come from.
    source: Source,
    /// Distance from the corner of the first card to the pointer.
    grip: Vec2,
}

/// The game program.
pub struct Solitaire {
    /// The cards.
    table: Table,
    /// The table before each move, the last one at the end.
    history: Vec<Table>,
    /// How many cards are turned over at once.
    draw: usize,
    /// The cards that are being moved.
    drag: Option<Drag>,
    /// The animation after winning.
    cascade: Option<Cascade>,
    /// Whether the player was asked to deal again.
    asking: bool,
    /// Shuffles the cards.
    random: Random,
}

impl Default for Solitaire {
    fn default() -> Self {
        let mut random = Random::from_clock();

        Self {
            table: Table::deal(&mut random),
            history: Vec::new(),
            draw: 3,
            drag: None,
            cascade: None,
            asking: false,
            random,
        }
    }
}

/// Places of the piles. They move together on narrow windows, where cards overlap sideways and
/// still show their ranks.
#[derive(Clone, Copy)]
struct Places {
    /// The green area on the screen.
    table: Rect,
    /// Distance between the left edges of two columns.
    step: f32,
}

impl Places {
    /// Fits seven columns into `table`.
    fn new(table: Rect) -> Self {
        let room = table.width() - 2.0 * MARGIN - cards::SIZE.x;

        Self {
            table,
            step: (room / 6.0).floor().max(16.0),
        }
    }

    /// The place of a card in the upper row, above the column with the same index.
    fn top(&self, column: u8) -> Rect {
        let left = MARGIN + f32::from(column) * self.step;

        Rect::from_min_size(self.table.min + vec2(left, MARGIN), cards::SIZE)
    }

    /// The place of a foundation.
    fn foundation(&self, index: usize) -> Rect {
        self.top(u8::try_from(index + 3).unwrap_or(6))
    }

    /// The place of the top card on the waste if `fanned` cards are visible.
    fn waste(&self, fanned: usize) -> Rect {
        // Narrow tables have no room for a fan before the first foundation.
        let room = ((2.0 * self.step - cards::SIZE.x) / 2.0).clamp(4.0, WASTE_STEP);
        let covered = fanned.saturating_sub(1);

        self.top(1)
            .translate(vec2(times(room.floor(), covered), 0.0))
    }

    /// The places of all cards in a column: those face down, then those face up.
    fn column(&self, table: &Table, index: usize) -> (Vec<Rect>, Vec<Rect>) {
        let column = &table.columns[index];
        let (hidden, shown) = (column.hidden.len(), column.shown.len());
        let base = self
            .top(u8::try_from(index).unwrap_or(6))
            .translate(vec2(0.0, cards::SIZE.y + MARGIN));

        let room = self.table.bottom() - base.bottom() - 4.0 - times(HIDDEN_STEP, hidden);
        let step = (room / times(1.0, shown.saturating_sub(1).max(1)))
            .floor()
            .clamp(MIN_SHOWN_STEP, SHOWN_STEP);

        let place = |offset: f32| base.translate(vec2(0.0, offset));
        let start = times(HIDDEN_STEP, hidden);

        (
            (0..hidden).map(|i| place(times(HIDDEN_STEP, i))).collect(),
            (0..shown).map(|i| place(start + times(step, i))).collect(),
        )
    }

    /// The place where the next card of a column would go, roughly.
    fn column_end(&self, table: &Table, index: usize) -> Rect {
        let (_, shown) = self.column(table, index);

        shown.last().copied().unwrap_or_else(|| {
            self.top(u8::try_from(index).unwrap_or(6))
                .translate(vec2(0.0, cards::SIZE.y + MARGIN))
        })
    }

    /// The movable cards at a position, and the place of the first one.
    fn source_at(&self, table: &Table, position: Pos2) -> Option<(Source, Rect)> {
        let waste = (Source::Waste, self.waste(table.fanned));
        let foundations = (0..4).map(|index| (Source::Foundation(index), self.foundation(index)));
        let columns = (0..7).flat_map(|index| {
            let (_, shown) = self.column(table, index);
            shown
                .into_iter()
                .enumerate()
                .map(move |(from, place)| (Source::Column(index, from), place))
        });

        // What is drawn last lies on top.
        foundations
            .chain([waste])
            .chain(columns)
            .rfind(|(source, place)| place.contains(position) && !table.cards(*source).is_empty())
    }
}

/// `count` times `value`.
fn times(value: f32, count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX)) * value
}

impl Solitaire {
    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 2] {
        let can_undo = !self.history.is_empty() && self.cascade.is_none();

        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&Deal", Action::Deal).shortcut("F2"),
                    Entry::separator(),
                    Entry::new("&Undo", Action::Undo)
                        .shortcut("Ctrl+Z")
                        .enabled(can_undo),
                    Entry::new("Draw &One", Action::Draw(1)).checked(self.draw == 1),
                    Entry::new("Draw &Three", Action::Draw(3)).checked(self.draw == 3),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Solitaire...", Action::About)],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(ui: &Ui) -> Option<Action> {
        ui.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::F2) {
                Some(Action::Deal)
            } else if input.consume_key(Modifiers::COMMAND, Key::Z) {
                Some(Action::Undo)
            } else {
                None
            }
        })
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, shell: &mut Shell) {
        match action {
            Action::Deal => self.deal(),
            Action::Undo => {
                if self.cascade.is_none()
                    && let Some(table) = self.history.pop()
                {
                    self.table = table;
                    self.drag = None;
                }
            }
            Action::Draw(count) => self.draw = count,
            Action::Exit => shell.send(Command::Dismiss(shell.window)),
            Action::About => shell.ask(MessageBox::about("Solitaire")),
        }
    }

    /// Starts a new game.
    fn deal(&mut self) {
        self.table = Table::deal(&mut self.random);
        self.history.clear();
        self.drag = None;
        self.cascade = None;
    }

    /// Tries a move and remembers the table before it if the move is legal.
    fn attempt(&mut self, play: impl FnOnce(&mut Table) -> bool) {
        let before = self.table.clone();

        if play(&mut self.table) {
            self.history.push(before);
        }
    }

    /// Draws cards, plays cards home by double click, and moves them by dragging.
    fn handle_pointer(&mut self, ui: &Ui, response: &Response, places: Places) {
        let (origin, pointer) =
            ui.input(|input| (input.pointer.press_origin(), input.pointer.interact_pos()));

        if response.clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let source = places.source_at(&self.table, pointer);
            let count = self.draw;

            if places.top(0).contains(pointer) && source.is_none() {
                self.attempt(|table| table.draw(count));
            } else if response.double_clicked()
                && let Some((source, _)) = source
                && !matches!(source, Source::Foundation(_))
            {
                self.attempt(|table| table.play_home(source));
            }
        }

        if response.drag_started()
            && let Some(origin) = origin
        {
            self.drag = places
                .source_at(&self.table, origin)
                .map(|(source, place)| Drag {
                    source,
                    grip: origin - place.min,
                });
        }

        if response.drag_stopped()
            && let Some(drag) = self.drag.take()
            && let Some(pointer) = pointer
        {
            let dropped = Rect::from_min_size(pointer - drag.grip, cards::SIZE);
            self.attempt(|table| drop_cards(table, drag.source, dropped, places));
        }
    }

    /// Draws all piles and the cards that are being dragged.
    fn paint(&self, painter: &Painter, places: Places, mouse: Option<Pos2>) {
        let table = &self.table;
        let dragged = self.drag.as_ref().map(|drag| drag.source);

        if table.stock.is_empty() {
            paint_empty_stock(painter, places.top(0));
        } else {
            paint_card(painter, places.top(0), None);
        }

        self.paint_waste(painter, places, dragged == Some(Source::Waste));

        for (index, pile) in table.foundations.iter().enumerate() {
            let taken = usize::from(dragged == Some(Source::Foundation(index)));
            let place = places.foundation(index);
            match pile.len().checked_sub(1 + taken) {
                Some(top) => paint_card(painter, place, Some(pile[top])),
                None => theme::outline(painter, place, theme::BLACK),
            }
        }

        for (index, column) in table.columns.iter().enumerate() {
            let (hidden, shown) = places.column(table, index);
            let left = match dragged {
                Some(Source::Column(from, first)) if from == index => first,
                _ => shown.len(),
            };

            for place in hidden {
                paint_card(painter, place, None);
            }

            for (card, place) in column.shown.iter().zip(shown).take(left) {
                paint_card(painter, place, Some(*card));
            }
        }

        if let (Some(drag), Some(mouse)) = (&self.drag, mouse) {
            let mut place = Rect::from_min_size((mouse - drag.grip).round(), cards::SIZE);
            for card in table.cards(drag.source) {
                paint_card(painter, place, Some(*card));
                place = place.translate(vec2(0.0, SHOWN_STEP));
            }
        }
    }

    /// Draws the fanned cards of the waste, without the top one if that is `taken`.
    fn paint_waste(&self, painter: &Painter, places: Places, taken: bool) {
        let waste = &self.table.waste;
        let fanned = self.table.fanned.min(waste.len());
        let first = waste.len() - fanned;

        // Below the only fanned card there may be another one to uncover.
        if taken && fanned == 1 && first > 0 {
            paint_card(painter, places.waste(1), Some(waste[first - 1]));
        }

        for index in 0..fanned - usize::from(taken && fanned > 0) {
            paint_card(painter, places.waste(index + 1), Some(waste[first + index]));
        }
    }

    /// Starts the animation once all cards are home, and asks for another game after it.
    fn show_cascade(&mut self, ui: &Ui, response: &Response, places: Places, shell: &mut Shell) {
        let now = ui.input(|input| input.time);
        let table = places.table;

        let cascade = self.cascade.get_or_insert_with(|| {
            let suits: Vec<Suit> = self
                .table
                .foundations
                .iter()
                .filter_map(|pile| Some(pile.first()?.suit))
                .collect();
            let place = |i: usize| (places.foundation(i).min - table.min).to_pos2();
            Cascade::new([0, 1, 2, 3].map(|i| (suits[i], place(i))), now)
        });

        let running = !self.asking && cascade.advance(now, table.size());
        cascade.paint(&ui.painter_at(table), table.min);

        if running && !response.clicked() {
            ui.ctx().request_repaint();
        } else if !self.asking {
            self.asking = true;
            shell.ask(MessageBox::confirm(
                "Solitaire",
                &["You have won!".into(), "Deal again?".into()],
            ));
        }
    }
}

/// Puts cards on the pile they overlap most, if the rules allow it.
fn drop_cards(table: &mut Table, source: Source, dropped: Rect, places: Places) -> bool {
    let foundations = (0..4).map(|i| (Target::Foundation(i), places.foundation(i)));
    let columns = (0..7).map(|i| (Target::Column(i), places.column_end(table, i)));
    let mut targets: Vec<_> = foundations
        .chain(columns)
        .map(|(target, place)| (target, place.intersect(dropped)))
        .filter(|(_, overlap)| overlap.is_positive())
        .collect();
    targets.sort_by(|(_, a), (_, b)| b.area().total_cmp(&a.area()));

    targets
        .into_iter()
        .any(|(target, _)| table.play(source, target))
}

/// Draws a card, or its back for `None`.
fn paint_card(painter: &Painter, place: Rect, card: Option<Card>) {
    let texture = cards::texture(painter.ctx(), card);
    sprite::paint_texture(painter, &texture, place.min);
}

/// Draws the circle that means: click to turn over the waste.
fn paint_empty_stock(painter: &Painter, place: Rect) {
    theme::outline(painter, place, theme::BLACK);
    painter.circle_stroke(place.center(), 20.0, Stroke::new(5.0, LIGHT_GREEN));
}

impl Program for Solitaire {
    fn title(&self) -> String {
        "Solitaire".into()
    }

    fn icon(&self) -> Icon {
        Icon::Solitaire
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(585.0, 400.0),
            min_client: vec2(240.0, 280.0),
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

        let table = client.with_min_y(bar.bottom() + 1.0);
        let painter = ui.painter_at(table);
        theme::fill(&painter, table, GREEN);

        let places = Places::new(table);
        let id = ui.scope_id().with("table");
        let response = ui.interact(table, id, Sense::CLICK | Sense::DRAG);
        response.widget_info(|| WidgetInfo::labeled(Role::Group, true, "Card table"));

        if self.table.is_won() {
            self.show_cascade(ui, &response, places, shell);
            return;
        }

        self.handle_pointer(ui, &response, places);

        let mouse = ui.input(|input| input.pointer.interact_pos());
        self.paint(&painter, places, mouse);

        if self.table.is_won() {
            ui.ctx().request_repaint();
        }
    }

    fn on_reply(&mut self, reply: Reply, shell: &mut Shell) {
        if !std::mem::take(&mut self.asking) {
            return;
        }

        if reply == Reply::Yes {
            self.deal();
        } else {
            shell.send(Command::Dismiss(shell.window));
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;
    use crate::tests;

    /// Drawing, dragging, playing home by double click and undoing, as a user would do it.
    #[test]
    fn plays_by_pointer() {
        let card = |rank, suit| Card { rank, suit };
        let mut game = Solitaire {
            draw: 1,
            ..Solitaire::default()
        };
        game.table = Table {
            stock: vec![card(1, Suit::Hearts)],
            ..Table::default()
        };
        game.table.columns[0].hidden = vec![card(5, Suit::Clubs)];
        game.table.columns[0].shown = vec![card(8, Suit::Hearts), card(7, Suit::Spades)];
        game.table.columns[1].shown = vec![card(9, Suit::Clubs)];

        let mut harness = tests::program(game);
        let area = tests::find(&harness, "Card table");
        let places = Places::new(area);
        tests::click(&mut harness, places.top(0).center(), 1);
        assert_eq!(harness.state().table.waste, [card(1, Suit::Hearts)]);

        tests::click(&mut harness, places.waste(1).center(), 2);
        assert_eq!(harness.state().table.foundations[0].len(), 1);

        let (_, shown) = places.column(&harness.state().table, 0);
        let target = places.column_end(&harness.state().table, 1).center();
        tests::drag(&mut harness, shown[0].min + vec2(30.0, 6.0), target);
        assert_eq!(harness.state().table.columns[1].shown.len(), 3);
        assert_eq!(
            harness.state().table.columns[0].shown,
            [card(5, Suit::Clubs)]
        );

        tests::press(&mut harness, Modifiers::COMMAND, Key::Z);
        assert_eq!(harness.state().table.columns[0].shown.len(), 2);
    }

    /// The last card starts the cascade, and the next game starts after the answer.
    #[test]
    fn winning() {
        let mut game = Solitaire {
            table: Table::default(),
            ..Solitaire::default()
        };
        for (pile, suit) in game.table.foundations.iter_mut().zip(Suit::ALL) {
            pile.extend((1..=13).map(|rank| Card { rank, suit }));
        }
        let last = game.table.foundations[3].pop().expect("the king");
        game.table.columns[6].shown = vec![last];

        let mut harness = tests::program(game);
        let places = Places::new(tests::find(&harness, "Card table"));
        tests::click(&mut harness, places.top(6).center() + vec2(0.0, 107.0), 2);
        assert!(harness.state().cascade.is_some());

        tests::click(&mut harness, places.table.center(), 1);
        assert!(harness.state().asking);
    }

    /// All places of a fresh game are on the table, from a phone to a large window.
    #[test]
    fn piles_fit_on_the_table() {
        let game = Table::deal(&mut Random::new(1));

        for size in [vec2(240.0, 320.0), vec2(585.0, 380.0), vec2(1600.0, 900.0)] {
            let table = Rect::from_min_size(pos2(30.0, 40.0), size);
            let places = Places::new(table);

            for index in 0..7 {
                assert!(
                    table.contains_rect(places.column_end(&game, index)),
                    "{size}"
                );
            }
            assert!(table.contains_rect(places.foundation(3)), "{size}");
        }
    }
}
