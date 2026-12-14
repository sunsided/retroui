//! Snake, and Snail.
//!
//! The player steers a snake to apples. It gets longer with each of them, and must not hit anything.
//! The snail does the same, but never gets longer, and is very slow.
#![forbid(unsafe_code)]

mod world;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Interaction, Key, Layout, MENU_HEIGHT,
    Menu, Modifiers, Pixels, Pos2, Random, Rect, Role, Sense, System, TRANSPARENT, Ui, Vec2,
    dialogs::MessageBox, vec2,
};

use world::{APPLES, Animal, Direction, HEIGHT, Notice, WIDTH, World};

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));
/// The icon of the program with the snail.
pub const SNAIL_ICON: Image = Image::new(include_str!("../assets/snail-icon.txt"));
/// The snail on its way to the right.
const SNAIL: Image = Image::new(include_str!("../assets/snail.txt"));
/// Something to eat.
const APPLE: Image = Image::new(include_str!("../assets/apple.txt"));
/// A piece of wall.
const WALL: Image = Image::new(include_str!("../assets/wall.txt"));

/// Edge length of a cell in pixels.
const PIXELS: usize = 16;
/// Edge length of a cell.
const CELL: f32 = 16.0;
/// Space around everything.
const MARGIN: f32 = 8.0;
/// Height of the line at the bottom.
const STATUS: f32 = 20.0;
/// Seconds between two steps in the first level.
const PAUSE: f64 = 0.15;
/// How much shorter that is in the next one.
const HASTE: f64 = 0.01;
/// It is never shorter than this.
const MIN_PAUSE: f64 = 0.06;
/// How many times longer all of that is for the snail.
const SLOWNESS: f64 = 10.0;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Start over.
    New,
    /// Stop until the player goes on.
    Pause,
    /// Close the window.
    Exit,
    /// Explain the keys.
    Controls,
    /// Show the version.
    About,
}

/// The game program.
pub struct Snake {
    /// The room with the snake.
    world: World,
    /// When the snake takes its next step. `None` while it waits for the player.
    next_step: Option<f64>,
    /// The best score of all games.
    best: usize,
    /// Makes the games.
    random: Random,
}

impl Snake {
    /// A new game. Where the apples are depends on `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self::with(Animal::Snake, seed)
    }

    /// The same with a snail.
    #[must_use]
    pub fn snail(seed: u64) -> Self {
        Self::with(Animal::Snail, seed)
    }

    /// A new game with this animal.
    fn with(animal: Animal, seed: u64) -> Self {
        let mut random = Random::new(seed);

        Self {
            world: World::new(animal, Random::new(random.bits())),
            next_step: None,
            best: 0,
            random,
        }
    }

    /// The name of the program.
    const fn name(&self) -> &'static str {
        match self.world.animal {
            Animal::Snake => "Snake",
            Animal::Snail => "Snail",
        }
    }

    /// The file with the best score. Its name has to begin like that of the module.
    const fn file(&self) -> &'static str {
        match self.world.animal {
            Animal::Snake => "winsnake.ini",
            Animal::Snail => "winsnail.ini",
        }
    }

    /// The column and row of the head.
    #[must_use]
    pub fn head(&self) -> (usize, usize) {
        (self.world.snake[0] % WIDTH, self.world.snake[0] / WIDTH)
    }

    /// Whether the snake waits for the player.
    #[must_use]
    pub const fn is_waiting(&self) -> bool {
        self.next_step.is_none()
    }

    /// How many lives are left.
    #[must_use]
    pub const fn lives(&self) -> usize {
        self.world.lives
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 2] {
        let about = match self.world.animal {
            Animal::Snake => "&About Snake...",
            Animal::Snail => "&About Snail...",
        };

        [
            Menu {
                title: "&Game",
                entries: vec![
                    Entry::new("&New", Action::New).shortcut("F2"),
                    Entry::new("&Pause", Action::Pause)
                        .shortcut("Space")
                        .enabled(!self.is_waiting()),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![
                    Entry::new("&Controls...", Action::Controls),
                    Entry::separator(),
                    Entry::new(about, Action::About),
                ],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::New => {
                self.world = World::new(self.world.animal, Random::new(self.random.bits()));
                self.next_step = None;
            }
            Action::Pause => self.next_step = None,
            Action::Exit => system.close(),
            Action::Controls => {
                let goal = match self.world.animal {
                    Animal::Snake => "Eat the apples, and do not hit the walls or yourself.",
                    Animal::Snail => "Eat the apples, and do not hit the walls. Take your time.",
                };
                let lines = [
                    "Arrow keys: turn".into(),
                    "Space: pause".into(),
                    "Or click where you want to go.".into(),
                    goal.into(),
                ];
                system.open(MessageBox::inform("Controls", &lines));
            }
            Action::About => system.about(self.name()),
        }
    }

    /// Lets the player steer, and moves the snake if its time has come. The game rests while another
    /// window is active.
    fn advance(&mut self, ui: &mut Ui, field: Rect) {
        let interaction = ui.area(Area::new("field", field, Role::Grid, "Field"));
        if !ui.is_active() || self.world.is_over() {
            self.next_step = None;
            return;
        }

        let now = ui.now();
        let keys = keys(ui);
        for direction in keys.into_iter().chain(self.pointed(interaction, field)) {
            self.world.turn(direction);
            self.next_step.get_or_insert(now);
        }

        let Some(time) = self.next_step else {
            return;
        };
        if now >= time {
            let pause = pause(self.world.animal, self.world.level);
            self.next_step = Some(now + pause);
            let notice = self.world.step();
            self.handle(ui, notice);
        }

        if let Some(time) = self.next_step {
            ui.repaint_after(seconds(time - now));
        }
    }

    /// The direction to a clicked place. The snake can only turn to its sides.
    fn pointed(&self, interaction: Interaction, field: Rect) -> Option<Direction> {
        let position = interaction.position.filter(|_| interaction.clicked())?;
        let head = corner(field, self.world.snake[0]) + Vec2::splat(CELL / 2.0);
        let way = position - head;

        Some(match self.world.heading() {
            Direction::Up | Direction::Down if way.x < 0.0 => Direction::Left,
            Direction::Up | Direction::Down => Direction::Right,
            Direction::Left | Direction::Right if way.y < 0.0 => Direction::Up,
            Direction::Left | Direction::Right => Direction::Down,
        })
    }

    /// Waits for the player after something has happened, and tells when the game is over.
    fn handle(&mut self, system: &mut System, notice: Option<Notice>) {
        let Some(notice) = notice else {
            return;
        };
        self.next_step = None;
        if notice != Notice::Over {
            return;
        }

        let score = self.world.score;
        let mut lines = vec![
            "The game is over.".into(),
            format!("You have {score} points."),
        ];
        if score > self.best {
            self.best = score;
            lines.push("Nobody was better than that!".into());
            lines.extend(
                system
                    .write_file(self.file(), &format!("best={score}\n"))
                    .err(),
            );
        }
        system.open(MessageBox::inform(self.name(), &lines));
    }

    /// Draws the field.
    fn paint(&self, ui: &mut Ui, field: Rect) {
        let World {
            walls,
            snake,
            apple,
            ..
        } = &self.world;
        let place = |cell| corner(field, cell);
        let walls = walls.iter().enumerate().filter(|(_, wall)| **wall);
        let walls: Vec<_> = walls.map(|(cell, _)| place(cell)).collect();

        ui.fill(field, Color::BLACK);
        ui.images(WALL.key(), &walls, || WALL.pixels());
        ui.image(&APPLE, place(*apple));

        if self.world.animal == Animal::Snail {
            let facing = self.world.facing();
            let name = (
                "snail",
                Direction::ALL.iter().position(|way| *way == facing),
            );
            ui.images(name, &[place(snake[0])], || snail(facing));
            return;
        }

        let links: Vec<_> = (0..snake.len()).map(|index| self.links(index)).collect();
        for shape in 0..16 {
            let parts = snake
                .iter()
                .zip(&links)
                .filter(|(_, links)| **links == shape);
            let corners: Vec<_> = parts.map(|(cell, _)| place(*cell)).collect();
            if !corners.is_empty() {
                ui.images(("snake", shape), &corners, || body(shape));
            }
        }
        paint_eyes(ui, place(snake[0]), links[0]);
    }

    /// The neighbours of a part of the snake: one bit per direction, in the order of
    /// [`Direction::ALL`].
    fn links(&self, index: usize) -> u8 {
        let snake = &self.world.snake;
        let before = index.checked_sub(1).and_then(|index| snake.get(index));
        let neighbors = [before, snake.get(index + 1)];
        let bits = Direction::ALL.into_iter().enumerate();

        bits.filter(|(_, direction)| neighbors.contains(&Some(&direction.step(snake[index]))))
            .map(|(bit, _)| 1 << bit)
            .sum()
    }

    /// Draws the line at the bottom.
    fn paint_status(&self, ui: &mut Ui, rect: Rect) {
        let World {
            level,
            lives,
            eaten,
            score,
            ..
        } = self.world;
        let news = match (self.world.is_over(), self.is_waiting()) {
            (true, _) => "Press F2 to start again.".into(),
            (_, true) => "Press an arrow key.".into(),
            _ => {
                let (left, best) = (APPLES - eaten, self.best.max(score));
                format!("Apples: {left}     Best: {best}")
            }
        };
        let text = format!("Level: {level}     Lives: {lives}     Score: {score}     {news}");

        ui.area(Area::new("status", rect, Role::Label, &text).sense(Sense::Nothing));
        ui.text(rect.left_center(), Align2::LEFT_CENTER, &text, Color::BLACK);
    }
}

/// The directions of all arrow keys that went down.
fn keys(ui: &mut Ui) -> Vec<Direction> {
    let mut directions = vec![
        (Key::ArrowUp, Direction::Up),
        (Key::ArrowRight, Direction::Right),
        (Key::ArrowDown, Direction::Down),
        (Key::ArrowLeft, Direction::Left),
    ];
    directions.retain(|(key, _)| ui.pressed(Modifiers::NONE, *key));

    directions
        .into_iter()
        .map(|(_, direction)| direction)
        .collect()
}

/// Seconds between two steps.
fn pause(animal: Animal, level: usize) -> f64 {
    let steps = u16::try_from(level - 1).unwrap_or(u16::MAX);

    let pause = HASTE.mul_add(-f64::from(steps), PAUSE).max(MIN_PAUSE);

    match animal {
        Animal::Snake => pause,
        Animal::Snail => SLOWNESS * pause,
    }
}

/// A time as the desktop wants it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the precision of a frame is enough"
)]
const fn seconds(time: f64) -> f32 {
    time as f32
}

/// Length of `count` cells in pixels.
fn cells(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX)) * CELL
}

/// The top left corner of a cell in the window.
fn corner(field: Rect, cell: usize) -> Pos2 {
    field.min + vec2(cells(cell % WIDTH), cells(cell / WIDTH))
}

/// The snail on its way in this direction. It also creeps up and down walls.
fn snail(direction: Direction) -> Pixels {
    const LAST: usize = PIXELS - 1;
    let right = SNAIL.pixels();

    let pixel = |index| {
        let (x, y) = (index % PIXELS, index / PIXELS);
        let (x, y) = match direction {
            Direction::Right => (x, y),
            Direction::Left => (LAST - x, y),
            Direction::Up => (LAST - y, x),
            Direction::Down => (y, x),
        };
        right.indices[y * PIXELS + x]
    };

    Pixels {
        width: PIXELS,
        indices: (0..PIXELS * PIXELS).map(pixel).collect(),
    }
}

/// A part of the snake that is connected to these neighbours, see [`Snake::links`].
fn body(links: u8) -> Pixels {
    /// Where the body begins and ends within the cell.
    const EDGES: std::ops::Range<usize> = 2..14;
    /// Palette index of the outline.
    const DARK: u8 = 2;
    /// Palette index of the skin.
    const LIGHT: u8 = 10;
    /// Palette index of the pattern.
    const PATTERN: u8 = 11;

    let has = |bit: u8| links & 1 << bit != 0;
    let is_inside = |x: usize, y: usize| match (EDGES.contains(&x), EDGES.contains(&y)) {
        (true, true) => true,
        (true, false) => has(if y < EDGES.start { 0 } else { 2 }),
        (false, true) => has(if x < EDGES.start { 3 } else { 1 }),
        (false, false) => false,
    };
    // What lies outside of the cell belongs to the neighbour, if there is one.
    let is_edge = |x: usize, y: usize| {
        let sides = [
            (y > 0).then(|| (x, y - 1)),
            (x + 1 < PIXELS).then(|| (x + 1, y)),
            (y + 1 < PIXELS).then(|| (x, y + 1)),
            (x > 0).then(|| (x - 1, y)),
        ];

        sides.into_iter().flatten().any(|(x, y)| !is_inside(x, y))
    };
    let pixel = |index| {
        let (x, y) = (index % PIXELS, index / PIXELS);
        match (is_inside(x, y), is_edge(x, y)) {
            (false, _) => TRANSPARENT,
            (true, true) => DARK,
            _ if (6..10).contains(&x) && (6..10).contains(&y) => PATTERN,
            _ => LIGHT,
        }
    };

    Pixels {
        width: PIXELS,
        indices: (0..PIXELS * PIXELS).map(pixel).collect(),
    }
}

/// Draws the eyes of the head, which look away from the rest of the snake.
fn paint_eyes(ui: &mut Ui, corner: Pos2, links: u8) {
    let [forward, side] = match links {
        // Upwards, if the neighbour is below.
        0b0100 => [vec2(0.0, -2.0), vec2(3.0, 0.0)],
        0b0001 => [vec2(0.0, 2.0), vec2(3.0, 0.0)],
        0b0010 => [vec2(-2.0, 0.0), vec2(0.0, 3.0)],
        _ => [vec2(2.0, 0.0), vec2(0.0, 3.0)],
    };

    for side in [side, -side] {
        let offset = forward + side;
        let center = corner + Vec2::splat(CELL / 2.0) + offset;
        ui.fill(
            Rect::from_center_size(center, Vec2::splat(4.0)),
            Color::WHITE,
        );
        ui.fill(
            Rect::from_center_size(center, Vec2::splat(2.0)),
            Color::BLACK,
        );
    }
}

impl Application for Snake {
    fn title(&self) -> String {
        self.name().into()
    }

    fn icon(&self) -> Image {
        match self.world.animal {
            Animal::Snake => ICON,
            Animal::Snail => SNAIL_ICON,
        }
    }

    fn layout(&self) -> Layout {
        let size = vec2(
            cells(WIDTH) + 2.0 * MARGIN,
            MENU_HEIGHT + 1.0 + cells(HEIGHT) + 2.0 * MARGIN + STATUS,
        );

        Layout::fixed(Border::Fixed, size)
    }

    fn on_start(&mut self, system: &mut System) {
        match system.read_file(self.file()) {
            Ok(text) => {
                let text = text.unwrap_or_default();
                let best = text.trim().strip_prefix("best=");
                self.best = best.and_then(|best| best.parse().ok()).unwrap_or(0);
            }
            Err(problem) => system.open(MessageBox::inform(self.name(), &[problem])),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (client, action) = ui.menu_bar(&self.menus());
        ui.fill(client, Color::FACE);

        let shortcuts = [(Key::Function(2), Action::New), (Key::Space, Action::Pause)];
        let mut pressed = shortcuts.to_vec();
        pressed.retain(|(key, _)| ui.pressed(Modifiers::NONE, *key));
        for action in action
            .into_iter()
            .chain(pressed.into_iter().map(|(_, a)| a))
        {
            self.run(action, ui);
        }

        let corner = client.min + Vec2::splat(MARGIN);
        let field = Rect::from_min_size(corner, vec2(cells(WIDTH), cells(HEIGHT)));
        self.advance(ui, field);
        self.paint(ui, field);

        let line = Rect::from_min_size(
            field.left_bottom() + vec2(0.0, MARGIN),
            vec2(field.width(), STATUS),
        );
        self.paint_status(ui, line);
    }
}
