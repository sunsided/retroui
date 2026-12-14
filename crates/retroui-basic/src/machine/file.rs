//! Files of text. They are read as a whole when they open, and written as a whole when they close.

use std::collections::BTreeMap;

use super::{FUNCTION_COST, Machine, Outside, object::MAX_CONTENT, print::Line};
use crate::{
    Fault, Kind, Value,
    image::{FileAction, Mode},
    value,
};

/// Most files that can be open. They may all close in a single frame, for which a module only has
/// limited time.
const MAX_FILES: usize = 8;
/// What it costs to read, write or delete a file, as the desktop waits for the disk.
const FILE_COST: usize = 2000;

/// The files that are open, by their numbers.
#[derive(Default)]
pub struct Files(BTreeMap<u8, File>);

/// A file that is open.
struct File {
    /// Its name.
    name: String,
    /// What happens to it.
    mode: Mode,
    /// All of it. For writing, this also knows the current column.
    contents: Line,
    /// How much of that was read already, in bytes.
    read: usize,
}

impl File {
    /// What was not read yet.
    fn rest(&self) -> &str {
        &self.contents.text[self.read..]
    }

    /// Reads a line without its end.
    fn line(&mut self) -> Result<String, Fault> {
        if self.rest().is_empty() {
            return Err(Fault::END_OF_FILE);
        }

        let rest = self.rest();
        let line = rest.split('\n').next().unwrap_or_default();
        let read = (line.len() + 1).min(rest.len());
        let line = line.trim_end_matches('\r').to_owned();
        self.read += read;

        Ok(line)
    }

    /// Reads a value up to the next comma or the end of the line. Spaces also end a number, and quotes
    /// can be around a text.
    fn item(&mut self, is_text: bool) -> Result<String, Fault> {
        self.skip(|letter| letter == ' ');
        let rest = self.rest();
        if rest.is_empty() {
            return Err(Fault::END_OF_FILE);
        }

        let item = if let Some(quoted) = rest.strip_prefix('"').filter(|_| is_text) {
            let text = quoted.split('"').next().unwrap_or_default().to_owned();
            self.read += (text.len() + 2).min(rest.len());
            text
        } else {
            let is_end = |letter| matches!(letter, ',' | '\n') || (letter == ' ' && !is_text);
            let text = rest.split(is_end).next().unwrap_or_default().to_owned();
            self.read += text.len();
            text.trim_end().to_owned()
        };

        self.skip(|letter| matches!(letter, ' ' | '\r'));
        if self.rest().starts_with([',', '\n']) {
            self.read += 1;
        }

        Ok(item)
    }

    /// Skips all characters that pass a test. They have one byte each.
    fn skip(&mut self, is_skipped: impl Fn(char) -> bool) {
        let rest = self.rest();
        self.read += rest.len() - rest.trim_start_matches(is_skipped).len();
    }
}

impl Machine {
    /// Carries out an operation that uses a file.
    #[inline(never)]
    pub(super) fn use_file(
        &mut self,
        action: FileAction,
        outside: &mut dyn Outside,
    ) -> Result<(), Fault> {
        self.charge(FUNCTION_COST);

        match action {
            FileAction::Open(mode) => {
                let number = self.pop_long()?;
                let name = self.pop().to_text()?;
                self.open_file(number, &name.to_lowercase(), mode, outside)
            }
            FileAction::Close => {
                // Closing a file that is not open does nothing.
                let number = u8::try_from(self.pop_long()?).unwrap_or(0);
                let file = self.files.0.remove(&number);
                file.map_or(Ok(()), |file| self.save(&file, outside))
            }
            FileAction::CloseAll => self.close_files(outside),
            FileAction::Kill => {
                let name = self.pop().to_text()?.to_lowercase();
                self.check_closed(&name)?;
                self.charge(2 * FILE_COST);
                outside.read_file(&name)?.ok_or(Fault::FILE_NOT_FOUND)?;
                outside.remove_file(&name)
            }
            FileAction::Write { is_first } => {
                let value = self.pop();
                self.write(|_| {
                    let comma = if is_first { "" } else { "," };
                    Ok(match &value {
                        Value::Text(text) => format!("{comma}\"{text}\""),
                        number => format!("{comma}{}", value::text(number)),
                    })
                })
            }
            FileAction::ReadItem(kind) => {
                let item = self.file(false)?.item(kind == Kind::Text)?;
                let value = match kind {
                    Kind::Text => Value::from_text(item)?,
                    kind => Value::Double(value::parse(&item)).convert(kind)?,
                };
                self.charge_text(&value);
                self.values.push(value);
                Ok(())
            }
            FileAction::ReadLine => {
                let line = Value::from_text(self.file(false)?.line()?)?;
                self.charge_text(&line);
                self.values.push(line);
                Ok(())
            }
        }
    }

    /// Opens a file.
    fn open_file(
        &mut self,
        number: i32,
        name: &str,
        mode: Mode,
        outside: &mut dyn Outside,
    ) -> Result<(), Fault> {
        let number = u8::try_from(number).ok().filter(|number| *number > 0);
        let number = number.ok_or(Fault::BAD_FILE_NUMBER)?;
        if self.files.0.contains_key(&number) {
            return Err(Fault::FILE_OPEN);
        }
        self.check_closed(name)?;
        if self.files.0.len() >= MAX_FILES {
            return Err(Fault::TOO_MANY_FILES);
        }

        self.charge(FILE_COST);
        let text = match (mode, outside.read_file(name)?) {
            (Mode::Input, None) => return Err(Fault::FILE_NOT_FOUND),
            (Mode::Output, _) | (_, None) => String::new(),
            (_, Some(text)) => text,
        };
        self.charge(text.len() / 16);
        self.check_room(text.len())?;
        let mut contents = Line::default();
        contents.add(&text);
        let file = File {
            name: name.into(),
            mode,
            contents,
            read: 0,
        };
        self.files.0.insert(number, file);

        Ok(())
    }

    /// Makes sure that a file is not open already.
    fn check_closed(&self, name: &str) -> Result<(), Fault> {
        if self.files.0.values().any(|file| file.name == name) {
            Err(Fault::FILE_OPEN)
        } else {
            Ok(())
        }
    }

    /// Makes sure that all open files together can have `more` bytes. They are read and written in a
    /// single frame, for which a module only has limited time.
    fn check_room(&self, more: usize) -> Result<(), Fault> {
        let sizes = self.files.0.values().map(|file| file.contents.text.len());

        if sizes.sum::<usize>() + more > MAX_CONTENT {
            Err(Fault::OUT_OF_MEMORY)
        } else {
            Ok(())
        }
    }

    /// Takes the number of a file that is open for writing, or for reading.
    fn file(&mut self, is_written: bool) -> Result<&mut File, Fault> {
        let number = u8::try_from(self.pop_long()?).unwrap_or(0);
        let file = self.files.0.get_mut(&number);
        let file = file.ok_or(Fault::BAD_FILE_NUMBER)?;
        if is_written == (file.mode == Mode::Input) {
            return Err(Fault::BAD_FILE_MODE);
        }

        Ok(file)
    }

    /// Takes the number of a file and adds a text, which can depend on the column.
    pub(super) fn write(
        &mut self,
        text: impl FnOnce(usize) -> Result<String, Fault>,
    ) -> Result<(), Fault> {
        let number = self.values.last().cloned();
        let column = self.file(true)?.contents.column;
        let text = text(column)?;
        self.charge(text.len() / 8);
        self.check_room(text.len())?;
        self.values.extend(number);
        self.file(true)?.contents.add(&text);

        Ok(())
    }

    /// Writes everything that is not in its file yet, and closes it. This also happens at the end of a
    /// program.
    ///
    /// # Errors
    /// The first problem. All files are closed anyway.
    pub fn close_files(&mut self, outside: &mut dyn Outside) -> Result<(), Fault> {
        let files = std::mem::take(&mut self.files.0);
        let results: Vec<_> = files
            .values()
            .map(|file| self.save(file, outside))
            .collect();

        results.into_iter().collect()
    }

    /// Writes a file that was closed.
    fn save(&mut self, file: &File, outside: &mut dyn Outside) -> Result<(), Fault> {
        if file.mode == Mode::Input {
            return Ok(());
        }
        self.charge(FILE_COST + file.contents.text.len() / 16);

        outside.write_file(&file.name, &file.contents.text)
    }

    /// Whether everything was read from a file.
    pub(super) fn is_at_end(&self, number: &Value) -> Result<bool, Fault> {
        let number = u8::try_from(number.to_long()?).unwrap_or(0);
        let file = self.files.0.get(&number).ok_or(Fault::BAD_FILE_NUMBER)?;

        Ok(file.mode != Mode::Input || file.rest().is_empty())
    }

    /// The first number that no open file has.
    pub(super) fn free_file(&self) -> Result<u8, Fault> {
        let mut numbers = 1..=u8::MAX;

        numbers
            .find(|number| !self.files.0.contains_key(number))
            .ok_or(Fault::TOO_MANY_FILES)
    }
}
