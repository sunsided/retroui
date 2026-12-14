//! Turns tokens into [`syntax`](crate::syntax).

mod declaration;
mod drawing;
mod expression;
mod file;
mod statement;

use crate::{
    Kind,
    lexer::{self, Token, Word},
    problem::{Position, Wrong, wrong},
    syntax::{TypeName, Unit},
};

/// How deep blocks and brackets may be nested. Otherwise a strange text could exhaust the stack.
const MAX_DEPTH: usize = 64;

/// Words that cannot be names.
const RESERVED: [&str; 54] = [
    "and", "as", "byval", "call", "case", "const", "debug", "declare", "dim", "do", "double",
    "else", "elseif", "end", "eqv", "erase", "exit", "for", "function", "global", "gosub", "goto",
    "if", "imp", "integer", "is", "let", "long", "loop", "mod", "next", "not", "on", "option",
    "or", "private", "public", "redim", "rem", "resume", "return", "select", "single", "static",
    "step", "stop", "string", "sub", "then", "to", "until", "wend", "while", "xor",
];

/// Parses a unit whose first line has the number `line`.
///
/// # Errors
/// Describes the first problem.
pub fn parse(source: &str, line: u32) -> Result<Unit, Wrong> {
    let mut parser = Parser {
        tokens: lexer::split(source, line)?,
        at: 0,
        depth: 0,
        operators: 0,
    };

    parser.unit()
}

/// Reads tokens from left to right.
struct Parser {
    /// All tokens. The last one is [`Token::End`].
    tokens: Vec<(Token, Position)>,
    /// Index of the next one. Never behind the last one.
    at: usize,
    /// How many blocks and brackets are open.
    depth: usize,
    /// How many operators the current statement has so far.
    operators: usize,
}

impl Parser {
    /// The next token.
    fn peek(&self) -> &Token {
        &self.tokens[self.at].0
    }

    /// The token after the next one.
    fn peek_second(&self) -> &Token {
        let last = self.tokens.len() - 1;

        &self.tokens[(self.at + 1).min(last)].0
    }

    /// Where the next token is.
    fn position(&self) -> Position {
        self.tokens[self.at].1
    }

    /// Whether everything was read.
    fn is_done(&self) -> bool {
        self.at + 1 >= self.tokens.len()
    }

    /// Goes on to the next token.
    fn advance(&mut self) {
        self.at = (self.at + 1).min(self.tokens.len() - 1);
    }

    /// Whether the next token is this keyword.
    fn is_word(&self, key: &str) -> bool {
        is_key(self.peek(), key)
    }

    /// Whether the next token is this symbol.
    fn is_symbol(&self, symbol: &str) -> bool {
        matches!(self.peek(), Token::Symbol(next) if *next == symbol)
    }

    /// Takes a keyword if it is next.
    fn take_word(&mut self, key: &str) -> bool {
        let is_next = self.is_word(key);
        if is_next {
            self.advance();
        }

        is_next
    }

    /// Takes a symbol if it is next.
    fn take_symbol(&mut self, symbol: &str) -> bool {
        let is_next = self.is_symbol(symbol);
        if is_next {
            self.advance();
        }

        is_next
    }

    /// Takes a keyword that has to be there.
    fn expect_word(&mut self, key: &str, shown: &str) -> Result<(), Wrong> {
        if self.take_word(key) {
            Ok(())
        } else {
            self.expected(shown)
        }
    }

    /// Takes a symbol that has to be there.
    fn expect_symbol(&mut self, symbol: &str) -> Result<(), Wrong> {
        if self.take_symbol(symbol) {
            Ok(())
        } else {
            self.expected(symbol)
        }
    }

    /// The problem that something else should be next.
    fn expected<T>(&self, what: &str) -> Result<T, Wrong> {
        wrong(self.position(), format!("Expected: {what}"))
    }

    /// Takes a name, which is no keyword.
    fn name(&mut self) -> Result<Word, Wrong> {
        match self.peek() {
            Token::Word(word) if !is_reserved(word) => {
                let word = word.clone();
                self.advance();
                Ok(word)
            }
            _ => self.expected("name"),
        }
    }

    /// Whether the statement ends here.
    fn is_at_end(&self) -> bool {
        *self.peek() == Token::End || self.is_symbol(":") || self.is_word("else")
    }

    /// Takes the end of a line, or a colon.
    fn expect_end(&mut self) -> Result<(), Wrong> {
        if *self.peek() == Token::End || self.is_symbol(":") {
            self.advance();
            Ok(())
        } else {
            self.expected("end of statement")
        }
    }

    /// Reads things that are separated by commas. There is at least one.
    fn list<T>(
        &mut self,
        mut item: impl FnMut(&mut Self) -> Result<T, Wrong>,
    ) -> Result<Vec<T>, Wrong> {
        let mut items = vec![item(self)?];
        while self.take_symbol(",") {
            items.push(item(self)?);
        }

        Ok(items)
    }

    /// Reads something that may contain others of its kind.
    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T, Wrong>) -> Result<T, Wrong> {
        if self.depth >= MAX_DEPTH {
            return wrong(self.position(), "Nested too deeply");
        }

        self.depth += 1;
        let result = read(self);
        self.depth -= 1;

        result
    }

    /// Reads `As` and a type, if they are there.
    fn type_name(&mut self) -> Result<Option<TypeName>, Wrong> {
        if !self.take_word("as") {
            return Ok(None);
        }

        for (key, kind) in [
            ("integer", Kind::Integer),
            ("long", Kind::Long),
            ("single", Kind::Single),
            ("double", Kind::Double),
            ("string", Kind::Text),
        ] {
            if self.take_word(key) {
                return Ok(Some(TypeName::Plain(kind)));
            }
        }
        let position = self.position();

        Ok(Some(TypeName::Record(self.name()?, position)))
    }
}

/// Whether a token is this keyword.
fn is_key(token: &Token, key: &str) -> bool {
    matches!(token, Token::Word(word) if word.suffix.is_none() && word.key == key)
}

/// Whether a word is a keyword.
pub fn is_reserved(word: &Word) -> bool {
    word.suffix.is_none() && (RESERVED.contains(&&*word.key) || word.key == "?")
}
