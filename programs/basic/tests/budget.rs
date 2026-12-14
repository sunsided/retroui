//! The larger example does what it promises, without a window.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use retroui_basic::{
    Fault, Machine, Moment, Outside, Pause, Project, Question, Reply, Value,
    object::{Event, Property},
};

/// The file of the example.
const BUDGET: &str = include_str!("../assets/budget.bas");

/// Number of the button "Cancel".
const CANCEL: i16 = 2;
/// Number of the button "Yes".
const YES: i16 = 6;
/// Number of the button "No".
const NO: i16 = 7;

/// The files of the program by their names, on a day in April 1992.
#[derive(Default)]
struct Disk {
    /// The contents of the files.
    files: BTreeMap<String, String>,
    /// Whether nothing can be written.
    is_full: bool,
}

impl Outside for Disk {
    fn print(&mut self, _: &str) {}

    fn time(&mut self) -> Moment {
        Moment {
            year: 1992,
            month: 4,
            day: 6,
            ..Moment::default()
        }
    }

    fn read_file(&mut self, name: &str) -> Result<Option<String>, Fault> {
        Ok(self.files.get(name).cloned())
    }

    fn remove_file(&mut self, name: &str) -> Result<(), Fault> {
        self.files.remove(name);

        Ok(())
    }

    fn write_file(&mut self, name: &str, text: &str) -> Result<(), Fault> {
        if self.is_full {
            return Err(Fault::DEVICE);
        }
        self.files.insert(name.into(), text.into());

        Ok(())
    }
}

/// The running example.
struct Budget {
    /// Runs it.
    machine: Machine,
    /// What it has stored.
    disk: Disk,
    /// The names of all forms and controls, in the order of the objects.
    names: Vec<String>,
}

impl Budget {
    /// Starts the program with these files.
    fn new(disk: Disk) -> Self {
        let project = Project::parse(BUDGET).expect("the file is valid");
        let items = project.units.iter().flat_map(|unit| &unit.items);
        let names = items.map(|item| item.name.clone()).collect();
        let mut machine = Machine::new(project.compile().expect("the program is valid"));
        machine.open(0);

        Self {
            machine,
            disk,
            names,
        }
    }

    /// Starts the program for the first time, with the entries that it offers.
    fn with_samples() -> Self {
        let mut budget = Self::new(Disk::default());
        assert_eq!(
            budget.question(),
            "There is no budget yet. Begin with an example?"
        );
        budget.answer(YES);

        budget
    }

    /// Goes on until the program waits for the user, or has ended.
    fn run(&mut self) -> Pause {
        loop {
            match self.machine.run(10_000, &mut self.disk) {
                Pause::Budget => {}
                Pause::Failed(fault, place) => panic!("{fault:?} at {place:?}"),
                pause => return pause,
            }
        }
    }

    /// The text of the message box that has to come next.
    #[track_caller]
    fn question(&mut self) -> String {
        match self.run() {
            Pause::Ask(Question::Message { text, .. }) => text.to_string(),
            pause => panic!("no message: {pause:?}"),
        }
    }

    /// Presses a button of the message box. No other one may follow.
    #[track_caller]
    fn answer(&mut self, button: i16) {
        self.machine.answer(Reply::Button(button));
        assert_eq!(self.run(), Pause::Idle);
    }

    /// The object with this name. Of a control array, it is the first one.
    fn find(&self, name: &str) -> u32 {
        let index = self.names.iter().position(|other| other == name);

        u32::try_from(index.expect(name)).expect("there are few objects")
    }

    /// Clicks a control.
    fn click(&mut self, name: &str) {
        self.machine.fire(self.find(name), Event::Click);
    }

    /// Clicks the head of the column with the amounts, which sorts by them.
    #[track_caller]
    fn sort_by_amount(&mut self) {
        // The objects of a control array that was designed follow each other.
        self.machine.fire(self.find("Header") + 3, Event::Click);
        assert_eq!(self.run(), Pause::Idle);
    }

    /// Presses a button or chooses an entry of a menu. No message may follow.
    #[track_caller]
    fn press(&mut self, name: &str) {
        self.click(name);
        assert_eq!(self.run(), Pause::Idle, "{name}");
    }

    /// Changes a property like the user does. No message may follow.
    #[track_caller]
    fn set(&mut self, name: &str, property: Property, value: Value) {
        let object = self.find(name);
        self.machine.set(object, property, value).expect(name);
        assert_eq!(self.run(), Pause::Idle, "{name}");
    }

    /// Types a text into a field.
    #[track_caller]
    fn write(&mut self, name: &str, text: &str) {
        self.set(name, Property::Text, Value::Text(text.into()));
    }

    /// The caption of a label.
    fn caption(&self, name: &str) -> String {
        let object = &self.machine.objects()[self.find(name) as usize];

        object.text(Property::Caption).to_string()
    }

    /// What the label next to the table says about the entries: how many there are, and their sum.
    fn summary(&self) -> (String, String) {
        let caption = self.caption("BalanceLabel");
        let lines: Vec<_> = caption.lines().collect();

        (lines[0].into(), lines[2].into())
    }

    /// One column of the table, without the lines that are empty.
    fn column(&self, column: usize) -> Vec<String> {
        let first = self.find("Cell");
        let mut cells: Vec<_> = self
            .machine
            .controls(first)
            .into_iter()
            .filter(|control| self.machine.predecessor(*control) == first)
            .map(|control| &self.machine.objects()[control as usize])
            .collect();
        cells.sort_by_key(|cell| cell.get(Property::Index).to_long().expect("it is a number"));

        let texts = cells.iter().skip(column).step_by(4);
        texts
            .map(|cell| cell.text(Property::Caption).to_string())
            .filter(|text| !text.is_empty())
            .collect()
    }

    /// Fills the dialog and confirms it.
    fn fill(&mut self, day: &str, note: &str, amount: &str) {
        self.write("DayText", day);
        self.write("NoteText", note);
        self.write("AmountText", amount);
        self.click("OkButton");
    }
}

/// Entries can be added, changed and removed, but only with a real day and amount.
#[test]
fn entries() {
    let mut budget = Budget::with_samples();
    assert_eq!(budget.summary(), ("Entries: 22".into(), "2,532.85".into()));

    budget.press("AddButton");
    for day in ["1992-02-30", "1991-02-29", "92-02-01", "1992-13-01", ""] {
        budget.fill(day, "Book", "10");
        assert_eq!(budget.question(), "The day has to look like 1992-04-06.");
        budget.answer(1);
    }
    for amount in ["", "x", "0", "-5", "1.2.3"] {
        budget.fill("1992-02-29", "Book", amount);
        assert!(budget.question().starts_with("The amount has to be"));
        budget.answer(1);
    }
    budget.fill("1992-02-29", "A \"good\", long book", "32,85");
    assert_eq!(budget.run(), Pause::Idle);
    assert_eq!(budget.summary(), ("Entries: 23".into(), "2,500.00".into()));

    // The new entry is selected, and stays that when the order changes.
    budget.sort_by_amount();
    budget.press("EditButton");
    budget.fill("1992-02-29", "Magazine", "2.85");
    assert_eq!(budget.run(), Pause::Idle);
    assert_eq!(budget.summary().1, "2,530.00");

    budget.click("RemoveButton");
    assert_eq!(budget.question(), "Remove \"Magazine\" of 1992-02-29?");
    budget.answer(NO);
    assert_eq!(budget.summary().0, "Entries: 23");
    budget.click("RemoveButton");
    budget.question();
    budget.answer(YES);
    assert_eq!(budget.summary(), ("Entries: 22".into(), "2,532.85".into()));
    // Nothing is selected now, so there is nothing to remove.
    budget.press("RemoveButton");
}

/// The table has an order and shows only what fits to the category and the text.
#[test]
fn order_and_filter() {
    let mut budget = Budget::with_samples();
    let days = budget.column(0);
    assert_eq!(days.len(), 10);
    assert!(days.is_sorted());

    budget.sort_by_amount();
    assert_eq!(
        budget.column(3)[..4],
        ["-850.00", "-850.00", "-850.00", "-599.00"]
    );
    budget.sort_by_amount();
    assert_eq!(
        budget.column(3)[..4],
        ["2,400.00", "2,400.00", "2,400.00", "-11.50"]
    );

    budget.write("FindText", "GROC");
    assert_eq!(budget.column(2), ["Groceries"; 6]);
    budget.set("Filter", Property::ListIndex, Value::Integer(3));
    assert_eq!(budget.summary(), ("Entries: 0".into(), "0.00".into()));
    budget.write("FindText", "");
    assert_eq!(budget.column(1), ["Home"; 4]);

    // Both charts can be drawn, also without any entry.
    for text in ["", "nothing"] {
        budget.write("FindText", text);
        budget.press("MonthItem");
        budget.press("CategoryItem");
    }
}

/// What was saved is there at the next start, and changes are not lost without a question.
#[test]
fn saving() {
    let mut budget = Budget::with_samples();
    budget.press("AddButton");
    budget.fill("1992-04-05", "A \"good\", long book", "32.85");
    assert_eq!(budget.run(), Pause::Idle);
    budget.set("LimitScroll", Property::Value, Value::Integer(30));

    budget.click("ExitItem");
    assert_eq!(budget.question(), "Save the changes?");
    budget.answer(CANCEL);
    assert!(budget.disk.files.is_empty());

    // Without room there is a message, and later it works.
    budget.disk.is_full = true;
    budget.click("SaveItem");
    assert!(
        budget
            .question()
            .starts_with("The budget cannot be saved: ")
    );
    budget.answer(1);
    budget.disk.is_full = false;
    budget.press("SaveItem");
    assert!(budget.disk.files["budget.txt"].starts_with("\"Household Budget 1\",3000\n"));
    budget.click("ExitItem");
    assert!(!matches!(budget.run(), Pause::Ask(_)));

    let mut again = Budget::new(budget.disk);
    assert_eq!(again.run(), Pause::Idle);
    assert_eq!(again.summary(), ("Entries: 23".into(), "2,500.00".into()));
    assert_eq!(again.caption("LimitLabel"), "Limit for a month:\n3,000.00");
    again.write("FindText", "book");
    // Quotes would end the text in the file.
    assert_eq!(again.column(2), ["A 'good', long book"]);

    // A new budget replaces the old one only when it is saved.
    again.press("NewItem");
    assert_eq!(again.summary().0, "Entries: 0");
    again.click("ExitItem");
    assert_eq!(again.question(), "Save the changes?");
    again.machine.answer(Reply::Button(NO));
    assert!(!matches!(again.run(), Pause::Ask(_)));
    assert!(again.disk.files["budget.txt"].contains("long book"));
}

/// A file that is no budget gives a message, and stays as it is.
#[test]
fn damaged_files() {
    for text in [
        "",
        "x",
        "\"Household Budget 1\",2000\n\"1992-02-30\",1,\"x\",1\n",
    ] {
        let files = [("budget.txt".to_string(), text.to_string())];
        let mut budget = Budget::new(Disk {
            files: files.into(),
            is_full: false,
        });
        assert!(budget.question().starts_with("The budget cannot be read: "));
        budget.answer(1);
        assert_eq!(budget.summary().0, "Entries: 0");
        assert_eq!(budget.disk.files["budget.txt"], text);
    }
}

/// A budget that is too large to be saved leaves the file as it was, also after the end.
#[test]
fn full_files() {
    let mut text = String::from("\"Household Budget 1\",2000\n");
    let line = format!("\"1992-01-05\",2,\"{}\",-1\n", "x".repeat(1000));
    // Files have at most 256 KiB.
    while text.len() + line.len() < 256 << 10 {
        text += &line;
    }
    let files = [("budget.txt".to_string(), text.clone())];
    let mut budget = Budget::new(Disk {
        files: files.into(),
        is_full: false,
    });
    assert_eq!(budget.run(), Pause::Idle);
    budget.press("AddButton");
    budget.fill("1992-02-01", &"y".repeat(1000), "1");
    assert_eq!(budget.run(), Pause::Idle);

    // It fails as often as anyone tries, until there is room again.
    for _ in 0..2 {
        budget.click("SaveItem");
        let message = "The budget cannot be saved: Out of memory.";
        assert_eq!(budget.question(), message);
        budget.answer(1);
        assert_eq!(budget.disk.files["budget.txt"], text);
    }
    budget.click("RemoveButton");
    budget.question();
    budget.answer(YES);
    budget.press("SaveItem");
    assert_eq!(budget.disk.files.len(), 1);
    assert_eq!(budget.disk.files["budget.txt"], text);
}
