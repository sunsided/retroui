//! The code of a program that is paused.

use std::collections::BTreeSet;

use retroui_app::Ui;
use retroui_basic::{Place, Project};

/// The lines of a form or module.
pub struct Listing {
    /// Its name and lines, for all of them.
    units: Vec<(String, Vec<String>)>,
    /// The line that the user has selected, or that comes next.
    pub selected: Place,
}

impl Listing {
    /// Keeps the code of a program that is about to run.
    pub fn new(project: &Project) -> Self {
        let units = project.units.iter().map(|unit| {
            // The font has nothing for a tabulator.
            let lines = unit.code.lines().map(|line| line.replace('\t', "    "));
            (unit.name.clone(), lines.collect())
        });

        Self {
            units: units.collect(),
            selected: Place { unit: 0, line: 1 },
        }
    }

    /// The title of the window.
    pub fn title(&self) -> String {
        let unit = self.units.get(self.selected.unit as usize);

        unit.map_or_else(String::new, |(name, _)| format!("{name}.Code"))
    }

    /// Draws the lines. A star is in front of those with a breakpoint, and an arrow in front of the one
    /// that comes `next`.
    pub fn show(&mut self, next: Option<Place>, breakpoints: &BTreeSet<Place>, ui: &mut Ui) {
        let unit = self.selected.unit;
        let Some((_, lines)) = self.units.get(unit as usize) else {
            return;
        };

        let marked = (1..).zip(lines).map(|(line, text)| {
            let place = Place { unit, line };
            let star = if breakpoints.contains(&place) {
                "*"
            } else {
                "  "
            };
            let arrow = if next == Some(place) { ">" } else { "  " };

            format!("{star}{arrow} {text}")
        });
        let marked: Vec<_> = marked.collect();
        let count = marked.len();
        let selected = self.selected.line.saturating_sub(1) as usize;

        let lines = marked.iter().map(String::as_str).collect();
        let picked = ui.list_box(("code", unit), ui.client(), lines, Some(selected));
        let step = if ui.is_active() {
            ui.step_selection(Some(selected), count)
        } else {
            None
        };
        if let Some(index) = picked.map(|picked| picked.index).or(step) {
            self.selected.line = u32::try_from(index + 1).unwrap_or(u32::MAX);
        }
    }
}
