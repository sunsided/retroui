//! Names of files.
//!
//! Names may use any script, but nothing that some file system or Windows refuses, so that files can
//! be copied anywhere.

/// Longest name in bytes, which is the limit of most file systems.
const MAX_LENGTH: usize = 255;

/// Names that are devices on every Windows up to today, whatever extension they have.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Turns what the user typed into a file name with the given extension, which has no point.
///
/// The extension is added if it is missing. Returns `None` if the name is not allowed.
#[must_use]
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
#[must_use]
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
#[must_use]
pub fn find<'a>(files: &'a [String], name: &str) -> Option<&'a String> {
    files.iter().find(|file| *file == name).or_else(|| {
        files
            .iter()
            .find(|file| file.to_lowercase() == name.to_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use proptest::prelude::*;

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

    proptest! {
        /// Whatever a program asks for, the name stays in the folder.
        #[test]
        fn no_name_leaves_the_folder(
            input in prop_oneof![any::<String>(), "[./\\\\:a-c \0]{0,12}"],
            extension in prop_oneof![any::<String>(), "[a-c./]{0,4}"],
        ) {
            if let Some(name) = file_name(&input, &extension) {
                let path = Path::new(&name);
                prop_assert_eq!(path.file_name().and_then(|name| name.to_str()), Some(&*name));
                prop_assert!(!name.contains(['/', '\\', ':', '\0']));
                prop_assert!(name.len() <= MAX_LENGTH);
            }
        }

        /// A name that was completed is complete, so that it is the same the next time.
        #[test]
        fn names_are_stable(input in any::<String>(), extension in "[a-zA-Z0-9]{1,4}") {
            if let Some(name) = file_name(&input, &extension) {
                prop_assert_eq!(file_name(&name, &extension), Some(name));
            }
        }
    }
}
