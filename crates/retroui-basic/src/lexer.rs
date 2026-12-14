//! Splits source text into words, numbers, texts and symbols.

use crate::{
    Kind, Value,
    problem::{Position, Wrong, wrong},
    value::{self, MAX_TEXT},
};

/// All symbols, the longer ones first.
const SYMBOLS: [&str; 20] = [
    "<=", ">=", "<>", "=", "<", ">", "+", "-", "*", "/", "\\", "^", "&", "(", ")", ",", ";", ":",
    ".", "#",
];

/// A name or a keyword. Upper and lower case do not matter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// As it was typed, for messages.
    pub text: String,
    /// In lower case, for comparing.
    pub key: String,
    /// The type that a character at the end stands for, as in `Name$`.
    pub suffix: Option<Kind>,
}

/// A part of the source text.
#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    /// A name or a keyword.
    Word(Word),
    /// A number or a text in quotes.
    Literal(Value),
    /// One of [`SYMBOLS`].
    Symbol(&'static str),
    /// The end of a line.
    End,
}

/// Splits a source text whose first line has the number `first`. The last token is always [`Token::End`].
///
/// # Errors
/// Describes the first thing that cannot be a part of a program.
pub fn split(source: &str, first: u32) -> Result<Vec<(Token, Position)>, Wrong> {
    let mut tokens = Vec::new();
    let mut is_continued = false;

    for (line, text) in (first..).zip(source.lines()) {
        let mut lexer = Lexer {
            rest: text,
            position: Position { line, column: 1 },
        };
        is_continued = lexer.read_line(&mut tokens)?;

        if !is_continued {
            tokens.push((Token::End, lexer.position));
        }
    }

    if is_continued || tokens.is_empty() {
        let position = tokens.last().map_or_else(Position::default, |last| last.1);
        tokens.push((Token::End, position));
    }

    Ok(tokens)
}

/// Reads one line.
struct Lexer<'a> {
    /// What was not read yet.
    rest: &'a str,
    /// Where that begins.
    position: Position,
}

impl<'a> Lexer<'a> {
    /// Reads the whole line. Returns whether it goes on in the next one, which an underscore at the
    /// end stands for.
    fn read_line(&mut self, tokens: &mut Vec<(Token, Position)>) -> Result<bool, Wrong> {
        loop {
            let spaces = self.rest.len() - self.rest.trim_start().len();
            self.take(spaces);

            if self.rest.is_empty() || self.rest.starts_with('\'') {
                return Ok(false);
            }
            if self.rest.trim_end() == "_" {
                return Ok(true);
            }

            let position = self.position;
            let token = self.token()?;
            if matches!(&token, Token::Word(word) if word.key == "rem") {
                return Ok(false);
            }

            tokens.push((token, position));
        }
    }

    /// Takes a number of bytes from the rest.
    fn take(&mut self, bytes: usize) -> &'a str {
        let (taken, rest) = self.rest.split_at(bytes);
        let letters = u32::try_from(taken.chars().count()).unwrap_or(u32::MAX);
        self.rest = rest;
        self.position.column = self.position.column.saturating_add(letters);

        taken
    }

    /// Takes everything up to the first character that does not fit.
    fn take_while(&mut self, fits: impl Fn(char) -> bool) -> &'a str {
        let end = self.rest.find(|c| !fits(c)).unwrap_or(self.rest.len());

        self.take(end)
    }

    /// The character `index` places ahead.
    fn peek(&self, index: usize) -> Option<char> {
        self.rest.chars().nth(index)
    }

    /// Reads one token. There has to be one.
    fn token(&mut self) -> Result<Token, Wrong> {
        let first = self.peek(0).unwrap_or('\0');
        let second = self.peek(1).unwrap_or('\0');

        if first.is_alphabetic() {
            return Ok(Token::Word(self.word()));
        }
        if first == '"' {
            return self.quoted();
        }
        if first.is_ascii_digit() || (first == '.' && second.is_ascii_digit()) {
            return self.number();
        }
        if first == '&' && matches!(second, 'H' | 'h' | 'O' | 'o') {
            return self.with_radix();
        }
        // The short form of `Debug.Print`.
        if first == '?' {
            self.take(1);
            return Ok(Token::Word(Word {
                text: "?".into(),
                key: "?".into(),
                suffix: None,
            }));
        }

        match SYMBOLS
            .iter()
            .find(|symbol| self.rest.starts_with(**symbol))
        {
            Some(symbol) => {
                self.take(symbol.len());
                Ok(Token::Symbol(symbol))
            }
            None => wrong(self.position, format!("Invalid character: {first}")),
        }
    }

    /// Reads a name or a keyword.
    fn word(&mut self) -> Word {
        let text = self.take_while(|c| c.is_alphanumeric() || c == '_');

        Word {
            text: text.into(),
            key: text.to_lowercase(),
            suffix: self.suffix(),
        }
    }

    /// Reads the character for the type of a name or number, if there is one.
    ///
    /// `&` and `#` are also operators or stand in front of other things. They only belong to the
    /// name if nothing else follows at once.
    fn suffix(&mut self) -> Option<Kind> {
        let is_alone = !self
            .peek(1)
            .is_some_and(|next| next.is_alphanumeric() || next == '"');
        let kind = match self.peek(0)? {
            '%' => Kind::Integer,
            '!' => Kind::Single,
            '$' => Kind::Text,
            '&' if is_alone => Kind::Long,
            '#' if is_alone => Kind::Double,
            _ => return None,
        };
        self.take(1);

        Some(kind)
    }

    /// Reads a text in quotes. Two quotes in it stand for one.
    fn quoted(&mut self) -> Result<Token, Wrong> {
        let start = self.position;
        let mut text = String::new();
        self.take(1);

        loop {
            text.push_str(self.take_while(|c| c != '"'));

            if self.rest.is_empty() {
                return wrong(start, "Missing quote at the end of the text");
            }
            self.take(1);
            if !self.rest.starts_with('"') {
                break;
            }
            text.push_str(self.take(1));
        }

        if text.len() > MAX_TEXT {
            return wrong(start, "Text too long");
        }

        Ok(Token::Literal(Value::Text(text.into())))
    }

    /// Reads a decimal number.
    fn number(&mut self) -> Result<Token, Wrong> {
        let start = self.position;
        let before = self.rest;
        self.take_while(|c| c.is_ascii_digit());
        if self.rest.starts_with('.') {
            self.take(1);
            self.take_while(|c| c.is_ascii_digit());
        }
        self.take_exponent();

        let digits = &before[..before.len() - self.rest.len()];
        let is_whole = digits.bytes().all(|byte| byte.is_ascii_digit());
        let number = Value::Double(value::parse(digits));

        let kind = self.suffix().unwrap_or_else(|| {
            let fits = |kind| is_whole && number.clone().convert(kind).is_ok();
            let mut kinds = [Kind::Integer, Kind::Long].into_iter();

            kinds.find(|kind| fits(*kind)).unwrap_or(Kind::Double)
        });

        match number.convert(kind) {
            Ok(number) => Ok(Token::Literal(number)),
            Err(fault) => wrong(start, fault.message()),
        }
    }

    /// Reads the exponent of a number, if there is one.
    fn take_exponent(&mut self) {
        let signed = usize::from(matches!(self.peek(1), Some('+' | '-')));
        let has_exponent = matches!(self.peek(0), Some('e' | 'E' | 'd' | 'D'))
            && self.peek(1 + signed).is_some_and(|c| c.is_ascii_digit());

        if has_exponent {
            self.take(1 + signed);
            self.take_while(|c| c.is_ascii_digit());
        }
    }

    /// Reads a hexadecimal or octal number. With four digits or less it has 16 bits, so `&HFFFF` is
    /// -1.
    fn with_radix(&mut self) -> Result<Token, Wrong> {
        let start = self.position;
        let is_hexadecimal = self.take(2).ends_with(['H', 'h']);
        let radix = if is_hexadecimal { 16 } else { 8 };
        let digits = self.take_while(|c| c.is_digit(radix));
        let suffix = self.suffix();

        let Ok(number) = u32::from_str_radix(digits, radix) else {
            return wrong(start, "Invalid number");
        };
        let long = Value::Long(number.cast_signed());
        let short = u16::try_from(number).map(|short| Value::Integer(short.cast_signed()));

        match suffix {
            None => Ok(Token::Literal(short.unwrap_or(long))),
            Some(kind) => long
                .convert(kind)
                .map(Token::Literal)
                .or_else(|fault| wrong(start, fault.message())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tokens of a text without their positions.
    fn tokens(source: &str) -> Vec<Token> {
        let tokens = split(source, 1).expect("it is valid");

        tokens.into_iter().map(|(token, _)| token).collect()
    }

    /// Reads a single literal.
    fn literal(source: &str) -> Value {
        match &tokens(source)[..] {
            [Token::Literal(value), Token::End] => value.clone(),
            other => panic!("{source} is {other:?}"),
        }
    }

    /// Numbers get the smallest type they fit into.
    #[test]
    fn literals() {
        assert_eq!(literal("32767"), Value::Integer(32767));
        assert_eq!(literal("32768"), Value::Long(32768));
        assert_eq!(literal("3000000000"), Value::Double(3e9));
        assert_eq!(literal("1.5"), Value::Double(1.5));
        assert_eq!(literal(".5!"), Value::Single(0.5));
        assert_eq!(literal("2E3"), Value::Double(2000.0));
        assert_eq!(literal("5&"), Value::Long(5));
        assert_eq!(literal("&HFFFF"), Value::Integer(-1));
        assert_eq!(literal("&HFFFF&"), Value::Long(65535));
        assert_eq!(literal("&H10000"), Value::Long(65536));
        assert_eq!(literal("&O17"), Value::Integer(15));
        assert_eq!(
            literal(r#""say ""hi""""#),
            Value::Text(r#"say "hi""#.into())
        );
    }

    /// `&` is an operator or a part of the name.
    #[test]
    fn suffixes() {
        let shown: Vec<_> = tokens("a& b&c$ & d")
            .into_iter()
            .map(|token| match token {
                Token::Word(word) => format!("{}{:?}", word.key, word.suffix),
                other => format!("{other:?}"),
            })
            .collect();

        assert_eq!(
            shown,
            [
                "aSome(Long)",
                "bNone",
                r#"Symbol("&")"#,
                "cSome(Text)",
                r#"Symbol("&")"#,
                "dNone",
                "End"
            ]
        );
    }

    /// Comments disappear, and an underscore joins lines.
    #[test]
    fn lines() {
        let source = "a ' b\nRem c\nd _\n e\n";
        let ends = tokens(source).into_iter().filter(|t| *t == Token::End);

        assert_eq!(tokens(source).len(), 6);
        assert_eq!(ends.count(), 3);
    }

    /// Problems tell where they are.
    #[test]
    fn problems() {
        let at = |source| split(source, 1).expect_err("it is wrong").0;

        assert_eq!(at("a\n b = \"x"), Position { line: 2, column: 6 });
        assert_eq!(at("ä @"), Position { line: 1, column: 3 });
        assert_eq!(at("99999%"), Position { line: 1, column: 1 });
    }
}
