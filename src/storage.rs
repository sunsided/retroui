//! Files that stay when retroui is closed.
//!
//! They live in the data folder of the user, or in the local storage of the browser. All files
//! are text in UTF-8. Names may use any script, but nothing that some file system or Windows
//! refuses, so that the folder can be copied anywhere. That also keeps names from leaving it.

#[cfg(not(target_arch = "wasm32"))]
#[path = "storage/native.rs"]
mod backend;
#[cfg(target_arch = "wasm32")]
#[path = "storage/web.rs"]
mod backend;

/// Longest name in bytes, which is the limit of most file systems.
const MAX_LENGTH: usize = 255;

/// Names that are devices on every Windows up to today, whatever extension they have.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Turns what the user typed into a file name with the given extension.
///
/// The extension is added if it is missing. Returns `None` if the name is not allowed.
pub fn file_name(input: &str, extension: &str) -> Option<String> {
    let input = input.trim();
    let has_extension = input
        .rsplit_once('.')
        .is_some_and(|(_, typed)| typed.eq_ignore_ascii_case(extension));
    let name = if has_extension {
        input.to_owned()
    } else {
        format!("{input}.{extension}")
    };

    let valid = name.len() <= MAX_LENGTH
        && !name.starts_with('.')
        && !name.contains(|c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c));

    (valid && !is_device(&name)).then_some(name)
}

/// Whether Windows takes the name for a device or a port.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_lowercase();
    let is_port = ["com", "lpt"].iter().any(|port| {
        stem.strip_prefix(port).is_some_and(|number| {
            ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"].contains(&number)
        })
    });

    is_port || DEVICES.contains(&stem.as_str())
}

/// How a name is shown: in capitals if it would also fit on a DOS disk, otherwise as it is.
pub fn display_name(name: &str) -> String {
    let is_short = |part: &str, length| {
        (1..=length).contains(&part.len())
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };

    match name.split_once('.') {
        Some((stem, extension)) if is_short(stem, 8) && is_short(extension, 3) => {
            name.to_ascii_uppercase()
        }
        _ => name.to_owned(),
    }
}

/// The file that `name` refers to, if there is one.
///
/// Some file systems do not distinguish upper and lower case, so this does not either.
pub fn find<'a>(files: &'a [String], name: &str) -> Option<&'a String> {
    files.iter().find(|file| *file == name).or_else(|| {
        files
            .iter()
            .find(|file| file.to_lowercase() == name.to_lowercase())
    })
}

/// All files with the given extension, sorted by name.
///
/// # Errors
/// Describes the problem if the storage cannot be read.
pub fn list(extension: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<_> = backend::list()?
        .into_iter()
        .filter(|name| file_name(name, extension).as_ref() == Some(name))
        .collect();
    names.sort_by_cached_key(|name| name.to_lowercase());

    Ok(names)
}

/// The contents of a file, or `None` if there is no such file.
///
/// # Errors
/// Describes the problem if the file exists but cannot be read as text.
pub fn read(name: &str) -> Result<Option<String>, String> {
    backend::read(name)
}

/// Creates or replaces a file.
///
/// # Errors
/// Describes the problem if there is no room or no permission. The old contents are kept then.
pub fn write(name: &str, text: &str) -> Result<(), String> {
    backend::write(name, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names of any script and length are completed, but cannot leave the folder.
    #[test]
    fn names() {
        for (input, expected) in [
            (" Letter ", "Letter.txt"),
            ("a-1_b.TXT", "a-1_b.TXT"),
            ("Größe & Straße.txt", "Größe & Straße.txt"),
            ("日記 2026", "日記 2026.txt"),
            ("notes.v2", "notes.v2.txt"),
            ("company", "company.txt"),
        ] {
            assert_eq!(file_name(input, "txt").as_deref(), Some(expected));
        }

        let long = "ä".repeat(126);
        assert_eq!(file_name(&long, "txt"), None, "256 bytes");

        for name in [
            "", "  ", ".txt", "..", "../a", "a/b", "a\\b", "c:a", "a\nb", "a?", "con", "LPT1.txt",
            "nul.old",
        ] {
            assert_eq!(file_name(name, "txt"), None, "{name:?}");
        }
    }

    /// Only names from the times of DOS are shown in capitals.
    #[test]
    fn short_names_are_shown_in_capitals() {
        assert_eq!(display_name("diary.txt"), "DIARY.TXT");

        for name in ["my diary.txt", "ninechars.txt", "größe.txt", "a.b.txt"] {
            assert_eq!(display_name(name), name);
        }
    }

    /// Case does not matter, unless there are two files that only differ in it.
    #[test]
    fn files_are_found_in_any_case() {
        let files = ["Ärger.txt", "a.txt", "A.txt"].map(String::from);

        assert_eq!(find(&files, "ärger.TXT"), Some(&files[0]));
        assert_eq!(find(&files, "A.txt"), Some(&files[2]));
        assert_eq!(find(&files, "b.txt"), None);
    }

    /// What was written can be listed and read, and replaced.
    #[test]
    fn files_round_trip() {
        assert_eq!(read("missing.tst"), Ok(None));

        write("b.tst", "old").unwrap();
        write("b.tst", "new\näöü").unwrap();
        write("a.tst", "").unwrap();

        assert_eq!(read("b.tst"), Ok(Some("new\näöü".into())));
        assert_eq!(list("tst").unwrap(), ["a.tst", "b.tst"]);
    }
}
