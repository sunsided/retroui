//! Errors while a program runs.

use std::fmt;

use serde::{Deserialize, Serialize};

/// An error that `On Error` can handle. The numbers are those of Visual Basic, so that `Err` has the
/// values that programs expect. Programs can make up others with the statement `Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault(pub i16);

impl Fault {
    /// `Return` without `GoSub`.
    pub const RETURN_WITHOUT_GOSUB: Self = Self(3);
    /// An argument has no meaning for a function.
    pub const ILLEGAL_CALL: Self = Self(5);
    /// A number does not fit into its type.
    pub const OVERFLOW: Self = Self(6);
    /// The arrays are too large.
    pub const OUT_OF_MEMORY: Self = Self(7);
    /// An array has no such element.
    pub const SUBSCRIPT: Self = Self(9);
    /// Division by zero.
    pub const DIVISION: Self = Self(11);
    /// A text and a number do not go together.
    pub const TYPE_MISMATCH: Self = Self(13);
    /// A text is too long.
    pub const STRING_SPACE: Self = Self(14);
    /// `Resume` outside of an error handler.
    pub const RESUME: Self = Self(20);
    /// Too many procedures have called each other.
    pub const STACK: Self = Self(28);

    /// No file is open with this number, or files cannot have it.
    pub const BAD_FILE_NUMBER: Self = Self(52);
    /// There is no such file.
    pub const FILE_NOT_FOUND: Self = Self(53);
    /// A file is only open for reading, or only for writing.
    pub const BAD_FILE_MODE: Self = Self(54);
    /// A file or number is in use already.
    pub const FILE_OPEN: Self = Self(55);
    /// A file cannot be read.
    pub const DEVICE: Self = Self(57);
    /// A file cannot be written.
    pub const DISK_FULL: Self = Self(61);
    /// Everything was read from a file.
    pub const END_OF_FILE: Self = Self(62);
    /// The name of a file is not allowed.
    pub const BAD_FILE_NAME: Self = Self(64);
    /// Too many files are open.
    pub const TOO_MANY_FILES: Self = Self(67);

    /// A control array has no such element.
    pub const NO_ELEMENT: Self = Self(340);
    /// A control array has this element already.
    pub const ELEMENT_LOADED: Self = Self(360);
    /// A control that was designed cannot be unloaded.
    pub const DESIGNED_ELEMENT: Self = Self(362);
    /// A property cannot have this value.
    pub const INVALID_PROPERTY: Self = Self(380);
    /// A list has no such line.
    pub const INVALID_INDEX: Self = Self(381);

    /// A form cannot become a dialog while it is visible.
    pub const ALREADY_VISIBLE: Self = Self(400);
    /// While there is a dialog, only another dialog can be shown.
    pub const BEHIND_DIALOG: Self = Self(401);

    /// A description for the user, like the one of `Error$`.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::RETURN_WITHOUT_GOSUB => "Return without GoSub",
            Self::ILLEGAL_CALL => "Illegal function call",
            Self::OVERFLOW => "Overflow",
            Self::OUT_OF_MEMORY => "Out of memory",
            Self::SUBSCRIPT => "Subscript out of range",
            Self::DIVISION => "Division by zero",
            Self::TYPE_MISMATCH => "Type mismatch",
            Self::STRING_SPACE => "Out of string space",
            Self::RESUME => "Resume without error",
            Self::STACK => "Out of stack space",
            Self::BAD_FILE_NUMBER => "Bad file name or number",
            Self::FILE_NOT_FOUND => "File not found",
            Self::BAD_FILE_MODE => "Bad file mode",
            Self::FILE_OPEN => "File already open",
            Self::DEVICE => "Device I/O error",
            Self::DISK_FULL => "Disk full",
            Self::END_OF_FILE => "Input past end of file",
            Self::BAD_FILE_NAME => "Bad file name",
            Self::TOO_MANY_FILES => "Too many files",
            Self::NO_ELEMENT => "Control array element doesn't exist",
            Self::ELEMENT_LOADED => "Control already loaded",
            Self::DESIGNED_ELEMENT => "Can't unload controls created at design time",
            Self::INVALID_PROPERTY => "Invalid property value",
            Self::INVALID_INDEX => "Invalid property array index",
            Self::ALREADY_VISIBLE => "Form already displayed; can't show modally",
            Self::BEHIND_DIALOG => "Can't show non-modal form when modal form is displayed",
            _ => "User-defined error",
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message())
    }
}
