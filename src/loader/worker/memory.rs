//! Limits the memory of a module by changing its file, as browsers have no setting for that.

/// Number of the section that describes the memory.
const MEMORY: u8 = 5;
/// Length of the mark and the version at the beginning of each module.
const HEADER: usize = 8;

/// The same module with a memory that never has more than `pages` pages. Returns `None` if it
/// needs more from the beginning, or is no module with a memory of its own.
pub fn limit(module: &[u8], pages: u32) -> Option<Vec<u8>> {
    let (header, mut rest) = module.split_at_checked(HEADER)?;
    let mut limited = header.to_vec();
    let mut is_limited = false;

    while let Some((&section, after)) = rest.split_first() {
        rest = after;
        let length = usize::try_from(number(&mut rest)?).ok()?;
        let (body, after) = rest.split_at_checked(length)?;
        rest = after;

        limited.push(section);
        if section == MEMORY {
            let body = limit_section(body, pages)?;
            write(u32::try_from(body.len()).ok()?, &mut limited);
            limited.extend(body);
            is_limited = true;
        } else {
            write(u32::try_from(length).ok()?, &mut limited);
            limited.extend(body);
        }
    }

    is_limited.then_some(limited)
}

/// The same for the section with the memory. There has to be exactly one, which is not shared and
/// has addresses of 32 bits.
fn limit_section(mut body: &[u8], pages: u32) -> Option<Vec<u8>> {
    let (count, flags) = (number(&mut body)?, number(&mut body)?);
    let first = number(&mut body)?;
    let last = match flags {
        0 => pages,
        1 => number(&mut body)?.min(pages),
        _ => return None,
    };

    if count != 1 || first > last || !body.is_empty() {
        return None;
    }

    let mut limited = vec![1, 1];
    write(first, &mut limited);
    write(last, &mut limited);

    Some(limited)
}

/// Reads a number, which has seven bits per byte, starting with the lowest.
fn number(bytes: &mut &[u8]) -> Option<u32> {
    let mut value = 0_u64;

    for shift in (0..35).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7F) << shift;

        if byte & 0x80 == 0 {
            return u32::try_from(value).ok();
        }
    }

    None
}

/// Writes a number in the same way.
fn write(mut value: u32, bytes: &mut Vec<u8>) {
    while value >= 0x80 {
        bytes.push(value.to_le_bytes()[0] | 0x80);
        value >>= 7;
    }

    bytes.push(value.to_le_bytes()[0]);
}

#[cfg(test)]
mod tests {
    use wasmi::{Engine, Instance, Linker, Module, Store};

    use super::*;

    /// How large the memory of a module can get, in pages.
    fn growth(module: &[u8]) -> u32 {
        let engine = Engine::default();
        let module = Module::new(&engine, module).expect("the module is valid");
        let mut store = Store::new(&engine, ());
        let instance: Instance = Linker::new(&engine)
            .instantiate_and_start(&mut store, &module)
            .expect("it starts");
        let memory = instance.get_memory(&store, "m").expect("it has a memory");

        while memory.grow(&mut store, 1).is_ok() {}

        u32::try_from(memory.size(&store)).expect("it is small")
    }

    /// The limit holds with and without one in the module, and the rest stays as it is.
    #[test]
    fn memory_is_limited() {
        let module = |memory: &str| {
            let text =
                format!(r#"(module (memory (export "m") {memory}) (data (i32.const 0) "x"))"#);
            wat::parse_str(text).expect("the module is valid")
        };

        assert_eq!(growth(&limit(&module("1"), 200).unwrap()), 200);
        assert_eq!(growth(&limit(&module("1 1000"), 200).unwrap()), 200);
        assert_eq!(growth(&limit(&module("1 3"), 200).unwrap()), 3);
        assert_eq!(limit(&module("201"), 200), None);
        assert_eq!(limit(b"\0asm\x01\0\0\0", 200), None);
        assert_eq!(limit(b"no module at all", 200), None);
    }
}
