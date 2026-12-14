//! Files that stay when retroui is closed.
//!
//! They live in the data folder of the user, or in the local storage of the browser. All files
//! are text in UTF-8. Names may use any script, but nothing that some file system or Windows
//! refuses, so that the folder can be copied anywhere. That also keeps names from leaving it.

use retroui_app::files::file_name;

#[cfg(not(target_arch = "wasm32"))]
#[path = "storage/native.rs"]
mod backend;
#[cfg(target_arch = "wasm32")]
#[path = "storage/web.rs"]
mod backend;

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

/// Deletes a file. Does nothing if there is none.
///
/// # Errors
/// Describes the problem if there is no permission.
pub fn remove(name: &str) -> Result<(), String> {
    backend::remove(name)
}

/// How many bytes the files take whose names pass the `filter`, with at least `least` for each.
///
/// # Errors
/// Describes the problem if the storage cannot be read.
pub fn size(filter: impl Fn(&str) -> bool, least: usize) -> Result<usize, String> {
    let names = backend::list()?.into_iter().filter(|name| filter(name));

    Ok(names.map(|name| backend::size(&name).max(least)).sum())
}

/// Names of all modules in the folder of applications, sorted. Browsers have none.
pub fn applications() -> Vec<String> {
    let mut names: Vec<_> = backend::applications()
        .into_iter()
        .filter(|name| file_name(name, "wasm").as_ref() == Some(name))
        .collect();
    names.sort_by_cached_key(|name| name.to_lowercase());

    names
}

/// The contents of a module in the folder of applications.
///
/// # Errors
/// Describes the problem if it cannot be read.
pub fn read_application(name: &str) -> Result<Vec<u8>, String> {
    backend::read_application(name)
}

/// Keeps a module that was just made: in the folder of applications, or as a download if there is
/// none. An older one with the same name is replaced if it `may_be_replaced`.
///
/// # Errors
/// Describes the problem if it cannot be written, or would replace anything else.
pub fn save_application(
    name: &str,
    bytes: &[u8],
    may_be_replaced: impl Fn(&[u8]) -> bool,
) -> Result<(), String> {
    if applications().iter().any(|known| known == name)
        && !read_application(name).is_ok_and(|old| may_be_replaced(&old))
    {
        return Err("There is another program with this name.".into());
    }

    backend::save_application(name, bytes)
}

#[cfg(test)]
pub use backend::install;

#[cfg(test)]
mod tests {
    use super::*;

    /// What was written can be listed and read, and replaced.
    #[test]
    fn files_round_trip() {
        assert_eq!(read("missing.tst"), Ok(None));

        write("b.tst", "old").unwrap();
        write("b.tst", "new\näöü").unwrap();
        write("a.tst", "").unwrap();

        assert_eq!(read("b.tst"), Ok(Some("new\näöü".into())));
        assert_eq!(list("tst").unwrap(), ["a.tst", "b.tst"]);
        assert_eq!(size(|name| name != "other", 5), Ok(15));

        assert_eq!(remove("b.tst"), Ok(()));
        assert_eq!(remove("b.tst"), Ok(()));
        assert_eq!(list("tst").unwrap(), ["a.tst"]);
    }
}
