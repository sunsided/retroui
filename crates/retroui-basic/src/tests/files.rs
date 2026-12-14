//! Tests of files.

use std::collections::BTreeMap;

use crate::{Fault, Machine, Moment, Outside, Pause, Source, compile};

/// Files in memory, and what was printed.
#[derive(Default)]
pub struct Disk {
    /// The files by their names.
    files: BTreeMap<String, String>,
    /// What was printed.
    printed: String,
}

impl Disk {
    /// What was printed.
    pub fn printed(&self) -> &str {
        &self.printed
    }
}

impl Outside for Disk {
    fn print(&mut self, text: &str) {
        self.printed.push_str(text);
    }

    fn time(&mut self) -> Moment {
        Moment::default()
    }

    fn read_file(&mut self, name: &str) -> Result<Option<String>, Fault> {
        if name.contains('/') {
            return Err(Fault::BAD_FILE_NAME);
        }

        Ok(self.files.get(name).cloned())
    }

    fn write_file(&mut self, name: &str, text: &str) -> Result<(), Fault> {
        self.files.insert(name.into(), text.into());

        Ok(())
    }

    fn remove_file(&mut self, name: &str) -> Result<(), Fault> {
        self.files.remove(name);

        Ok(())
    }
}

/// Runs the code of a procedure up to its end.
pub fn run(disk: &mut Disk, code: &str) -> Machine {
    let text = format!("Sub Main ()\n{code}\nEnd Sub");
    let source = Source {
        text: &text,
        line: 0,
        items: &[],
    };
    let image = compile(&[source]).unwrap_or_else(|problem| panic!("{problem}\n{text}"));
    let mut machine = Machine::new(image);
    machine.start(0, Vec::new()).unwrap();

    loop {
        match machine.run(1000, disk) {
            Pause::Budget => {}
            Pause::Idle | Pause::Ended => return machine,
            pause => panic!("{pause:?}\n{text}"),
        }
    }
}

/// What is written can be read again.
#[test]
fn round_trip() {
    let mut disk = Disk::default();
    run(
        &mut disk,
        "n = FreeFile: Open \"Data.TXT\" For Output As #n\n\
         Print #n, \"line, with comma\": Print #n, 1; 2, \"z\"; Tab(3); \"t\"\nPrint #n,\n\
         Write #n, \"a, b\", 1.5, -3: Write #n, \"last\"\nClose #n\n\
         Open \"data.txt\" For Append As 1: Print #1, \"end\";: Write #1, 7, 8;: Close",
    );
    let expected = "line, with comma\n 1  2         z\n  t\n\n\"a, b\",1.5,-3\n\"last\"\nend7,8\n";
    assert_eq!(disk.files["data.txt"], expected);

    run(
        &mut disk,
        "Dim a(1) As String\nOpen \"data.txt\" For Input As #1\n\
         Line Input #1, a(0): Debug.Print a(0)\nInput #1, i%, d#, a(1): Debug.Print i% + d#; a(1)\n\
         Input #1, t$: Debug.Print \"[\" & t$ & \"]\";: Line Input #1, t$: Debug.Print \"[\" & t$ & \"]\"\n\
         Input #1, a(1), s!, i%: Debug.Print a(1); s!; i%\n\
         While Not EOF(1): Input #1, t$: Debug.Print t$: Wend\nClose 1: Close 1",
    );
    assert_eq!(
        disk.printed,
        "line, with comma\n 3 z\n[t][]\na, b 1.5 -3 \nlast\nend7\n8\n"
    );
}

/// Files of other programs end their lines as they like, and may lack everything.
#[test]
fn foreign_files() {
    let mut disk = Disk::default();
    let text = "one\r\n 2 , 3\r\n\"open\nx";
    disk.files.insert("a.txt".into(), text.into());
    run(
        &mut disk,
        "Open \"a.txt\" For Input As 1: Line Input #1, t$: Input #1, a, b: Debug.Print t$; a; b;\n\
         Input #1, t$: Debug.Print Len(t$); EOF(1)",
    );
    assert_eq!(disk.printed, "one 2  3  6 -1 \n");
}

/// Files are also written when the program ends without closing them.
#[test]
fn unclosed_files() {
    let mut disk = Disk::default();
    let mut machine = run(
        &mut disk,
        "Open \"a.txt\" For Output As 1: Print #1, 5;: End",
    );
    assert!(disk.files.is_empty());
    machine.close_files(&mut disk).unwrap();
    assert_eq!(disk.files["a.txt"], " 5 ");
}

/// Everything that can go wrong has its number.
#[test]
fn faults() {
    let mut disk = Disk::default();
    disk.files.insert("a.txt".into(), "x".into());
    for (code, expected) in [
        ("Open \"b.txt\" For Input As 1", 53),
        ("Kill \"b.txt\"", 53),
        ("Open \"a/b\" For Output As 1", 64),
        ("Open \"a.txt\" For Input As 0", 52),
        ("Open \"c.txt\" For Input As 300", 52),
        ("Print #2, 1", 52),
        ("x = EOF(2)", 52),
        (
            "Open \"a.txt\" For Input As 1: Open \"b.txt\" For Output As 1",
            55,
        ),
        (
            "Open \"a.txt\" For Input As 1: Open \"A.txt\" For Output As 2",
            55,
        ),
        ("Open \"a.txt\" For Input As 1: Kill \"a.txt\"", 55),
        ("Open \"a.txt\" For Input As 1: Print #1, 1", 54),
        ("Open \"b.txt\" For Output As 1: Line Input #1, t$", 54),
        ("Open \"a.txt\" For Input As 1: Input #1, t$, t$", 62),
        ("For i = 1 To 9: Open \"f\" & i For Output As i: Next", 67),
        (
            "Open \"b.txt\" For Output As 1: t$ = Space$(30000): For i = 1 To 9: Print #1, t$: Next",
            7,
        ),
    ] {
        disk.printed.clear();
        let code = format!("On Error GoTo Wrong\n{code}\nExit Sub\nWrong: Debug.Print Err;");
        run(&mut disk, &code);
        assert_eq!(disk.printed, format!(" {expected} "), "{code}");
    }

    run(&mut disk, "Kill \"A.TXT\"");
    assert!(disk.files.is_empty());
}

/// The words of these statements are still allowed as names.
#[test]
fn names_of_statements() {
    let mut disk = Disk::default();
    run(
        &mut disk,
        "Open = 1: Close = 2: Input = 3: Write = 4: Output = 5: Append = 6\n\
         Debug.Print Open + Close + Input + Write + Output + Append",
    );
    assert_eq!(disk.printed, " 21 \n");
}
