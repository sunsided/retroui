//! The tiles, and which of them are a pair.

/// The picture on a tile. Numbers count from 1 on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// 1 to 9 circles.
    Dots(u8),
    /// 1 to 9 sticks.
    Bamboo(u8),
    /// 1 to 9 as a Chinese character.
    Characters(u8),
    /// East, south, west and north.
    Wind(u8),
    /// Red, green and white.
    Dragon(u8),
    /// Four flowers. Any two of them are a pair.
    Flower(u8),
    /// Four seasons. Any two of them are a pair.
    Season(u8),
}

impl Face {
    /// Whether two tiles can be taken together.
    #[must_use]
    pub fn matches(self, other: Self) -> bool {
        match (self, other) {
            (Self::Flower(_), Self::Flower(_)) | (Self::Season(_), Self::Season(_)) => true,
            _ => self == other,
        }
    }

    /// A description for screen readers.
    #[must_use]
    pub fn name(self) -> String {
        let pick = |names: &[&str], number: u8| names[usize::from(number - 1)].to_owned();

        match self {
            Self::Dots(number) => format!("Dots {number}"),
            Self::Bamboo(number) => format!("Bamboo {number}"),
            Self::Characters(number) => format!("Characters {number}"),
            Self::Wind(number) => pick(
                &["East wind", "South wind", "West wind", "North wind"],
                number,
            ),
            Self::Dragon(number) => pick(&["Red dragon", "Green dragon", "White dragon"], number),
            Self::Flower(number) => {
                pick(&["Plum", "Orchid", "Chrysanthemum", "Bamboo plant"], number)
            }
            Self::Season(number) => pick(&["Spring", "Summer", "Autumn", "Winter"], number),
        }
    }
}

/// All 144 tiles in pairs.
pub fn pairs() -> Vec<[Face; 2]> {
    let numbers = (1..=9).flat_map(|number| {
        [
            Face::Dots(number),
            Face::Bamboo(number),
            Face::Characters(number),
        ]
    });
    let winds = (1..=4).map(Face::Wind);
    let dragons = (1..=3).map(Face::Dragon);
    let twice = numbers.chain(winds).chain(dragons);

    twice
        .flat_map(|face| [[face; 2]; 2])
        .chain([
            [Face::Flower(1), Face::Flower(2)],
            [Face::Flower(3), Face::Flower(4)],
            [Face::Season(1), Face::Season(2)],
            [Face::Season(3), Face::Season(4)],
        ])
        .collect()
}
