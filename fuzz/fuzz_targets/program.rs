//! Reads, compiles and runs any text as a program for Basic Workshop.
//!
//! What follows a zero byte is a line for the Immediate window, which is carried out in whatever
//! procedure is running.

#![no_main]

use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use retroui_basic::{Debugger, Fault, Machine, Moment, Outside, Pause, Project, Reply};

/// How much the program may do before something else happens.
const BUDGET: u32 = 500;
/// How often it goes on.
const ROUNDS: usize = 40;

/// A desktop that only exists in memory.
#[derive(Default)]
struct Desktop {
    /// The files by their names.
    files: BTreeMap<String, String>,
}

impl Outside for Desktop {
    fn print(&mut self, _text: &str) {}

    fn time(&mut self) -> Moment {
        Moment::default()
    }

    fn read_file(&mut self, name: &str) -> Result<Option<String>, Fault> {
        Ok(self.files.get(name).cloned())
    }

    fn write_file(&mut self, name: &str, text: &str) -> Result<(), Fault> {
        if self.files.len() >= 8 {
            return Err(Fault::DISK_FULL);
        }
        self.files.insert(name.into(), text.into());

        Ok(())
    }

    fn remove_file(&mut self, name: &str) -> Result<(), Fault> {
        self.files.remove(name);

        Ok(())
    }
}

/// Lets everything happen once that the program has a procedure for.
fn fire_all(machine: &mut Machine) {
    for index in 0..machine.objects().len() {
        let object = u32::try_from(index).expect("programs are small");
        for event in machine.objects()[index].class.events() {
            let count = event.parameters().len();
            machine.fire_with(object, *event, &[1, 0, 10, 20][..count]);
        }
    }
}

/// Carries out a line in the procedure that is running, if there is one.
fn execute(line: &str, machine: &mut Machine, debugger: &mut Debugger, desktop: &mut Desktop) {
    let Some(procedure) = machine.procedure() else {
        return;
    };

    if let Ok(snippet) = debugger.compile(line, procedure) {
        // Whatever goes wrong there, the program goes on.
        let _ = machine.execute(&snippet, desktop);
    }
}

fuzz_target!(|text: &str| {
    let (file, line) = text.split_once('\0').unwrap_or((text, ""));
    let Ok(project) = Project::parse(file) else {
        return;
    };
    let written = project.to_text();
    let read = Project::parse(&written).expect("a project can be read again");
    assert_eq!(read.to_text(), written);

    let Ok((image, mut debugger)) = project.compile_for_debugger() else {
        return;
    };
    let (mut machine, mut desktop) = (Machine::new(image), Desktop::default());
    machine.open(0);

    for round in 0..ROUNDS {
        match machine.run(BUDGET, &mut desktop) {
            Pause::Idle | Pause::DoEvents => fire_all(&mut machine),
            Pause::Ask(_) => {
                machine.answer(Reply::Button(1));
                machine.answer(Reply::Text("7".into()));
            }
            Pause::Ended => break,
            Pause::Budget | Pause::Break(_) | Pause::Failed(..) => {}
        }
        if round % 8 == 1 {
            execute(line, &mut machine, &mut debugger, &mut desktop);
        }
    }
    let _ = machine.close_files(&mut desktop);
});
