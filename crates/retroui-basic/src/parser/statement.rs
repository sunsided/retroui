//! Statements.

use super::{Parser, is_key};
use crate::{
    lexer::Token,
    problem::{Wrong, wrong},
    syntax::{
        Action, Block, Condition, Exit, Expression, Handler, Label, PrintItem, PrintTarget,
        Statement, Test,
    },
    value::{Binary, Value},
};

/// What can follow `End` to close a block.
const CLOSED: [&str; 5] = ["if", "select", "sub", "function", "type"];

impl Parser {
    /// Reads statements in several lines, up to a keyword that does not begin one.
    pub(super) fn block(&mut self) -> Result<Block, Wrong> {
        self.nested(|parser| {
            let mut block = Block::new();

            while !parser.is_done() {
                if *parser.peek() == Token::End || parser.is_symbol(":") {
                    parser.advance();
                } else if parser.closes_block() {
                    break;
                } else if let Some(label) = parser.label() {
                    block.push(label);
                } else {
                    block.push(parser.statement()?);
                    parser.expect_end()?;
                }
            }

            Ok(block)
        })
    }

    /// Reads statements up to the end of the line or `Else`.
    fn line_block(&mut self) -> Result<Block, Wrong> {
        self.nested(|parser| {
            let mut block = Block::new();

            // `If a Then 100` jumps.
            if matches!(parser.peek(), Token::Literal(_)) {
                let position = parser.position();
                let action = Action::GoTo(parser.target()?);
                block.push(Statement { position, action });
            }

            loop {
                if *parser.peek() == Token::End || parser.is_word("else") {
                    return Ok(block);
                }
                if parser.take_symbol(":") {
                    continue;
                }

                block.push(parser.statement()?);
                if !parser.is_at_end() {
                    return parser.expected("end of statement");
                }
            }
        })
    }

    /// Whether the next token belongs to the block around this one.
    fn closes_block(&self) -> bool {
        let keys = ["else", "elseif", "case", "next", "loop", "wend"];
        let ends = self.is_word("end") && CLOSED.iter().any(|key| is_key(self.peek_second(), key));

        ends || keys.iter().any(|key| self.is_word(key))
    }

    /// Reads a label if there is one. It has to be at the beginning of a line.
    fn label(&mut self) -> Option<Statement> {
        let begins_line = self.at == 0 || self.tokens[self.at - 1].0 == Token::End;
        if !begins_line {
            return None;
        }

        let position = self.position();
        let name = match (self.peek(), self.peek_second()) {
            (Token::Literal(Value::Integer(number)), _) => number.to_string(),
            (Token::Literal(Value::Long(number)), _) => number.to_string(),
            // These are statements without anything else.
            (Token::Word(word), Token::Symbol(":"))
                if matches!(&*word.key, "print" | "cls" | "close") =>
            {
                return None;
            }
            (Token::Word(word), Token::Symbol(":")) if !super::is_reserved(word) => {
                word.key.clone()
            }
            _ => return None,
        };
        self.advance();

        Some(Statement {
            position,
            action: Action::Label(name),
        })
    }

    /// Reads the name of a label to jump to.
    fn target(&mut self) -> Result<Label, Wrong> {
        let position = self.position();
        let name = match self.peek() {
            Token::Literal(Value::Integer(number)) => number.to_string(),
            Token::Literal(Value::Long(number)) => number.to_string(),
            Token::Word(word) if !super::is_reserved(word) => word.key.clone(),
            _ => return self.expected("label"),
        };
        self.advance();

        Ok(Label { name, position })
    }

    /// Reads a statement.
    fn statement(&mut self) -> Result<Statement, Wrong> {
        let position = self.position();
        self.operators = 0;

        let action = if let Some(action) = self.declaration_statement()? {
            action
        } else if let Some(action) = self.file_statement()? {
            action
        } else if let Some(action) = self.keyword_statement()? {
            action
        } else {
            self.plain_statement()?
        };

        Ok(Statement { position, action })
    }

    /// Reads a statement that begins with a keyword, if there is one.
    fn keyword_statement(&mut self) -> Result<Option<Action>, Wrong> {
        let key = match self.peek() {
            Token::Word(word) if word.suffix.is_none() => word.key.clone(),
            _ => return Ok(None),
        };
        // This one is no keyword, only a statement.
        if key == "error" && !matches!(self.peek_second(), Token::Symbol("=" | "(")) {
            self.advance();
            return Ok(Some(Action::Raise(self.expression()?)));
        }
        if key == "randomize" {
            self.advance();
            return self.randomize().map(Some);
        }

        let read: fn(&mut Self) -> Result<Action, Wrong> = match &*key {
            "if" => Self::condition,
            "select" => Self::select,
            "for" => Self::counter,
            "do" => Self::repeat,
            "while" => Self::while_loop,
            "on" => Self::on,
            "exit" => Self::exit,
            "goto" => |parser: &mut Self| parser.target().map(Action::GoTo),
            "gosub" => |parser: &mut Self| parser.target().map(Action::GoSub),
            "return" => |_: &mut Self| Ok(Action::Return),
            "end" => |_: &mut Self| Ok(Action::End),
            "stop" => |_: &mut Self| Ok(Action::Stop),
            "resume" => Self::resume,
            "static" => |parser: &mut Self| parser.list(Self::variable).map(Action::Static),
            "redim" => Self::redim,
            "erase" => |parser: &mut Self| parser.list(Self::plain_path).map(Action::Erase),
            "call" => |parser: &mut Self| parser.path().map(Action::Call),
            "let" => Self::plain_statement,
            "debug" => Self::debug,
            "?" => Self::print,
            _ => return Ok(None),
        };
        self.advance();

        read(self).map(Some)
    }

    /// Reads an assignment, or a call without `Call`.
    fn plain_statement(&mut self) -> Result<Action, Wrong> {
        if let Some(action) = self.drawing()? {
            return Ok(action);
        }
        let start = self.at;
        let target = self.path()?;
        if self.take_symbol("=") {
            return Ok(Action::Assign(target, self.expression()?));
        }

        // In `Show (a), b` the brackets belong to the first argument only.
        self.at = start;
        let mut path = self.called_path()?;
        let arguments = self.open_arguments()?;
        if !arguments.is_empty()
            && let Some(last) = path.parts.last_mut()
        {
            last.arguments = Some(arguments);
        }

        Ok(Action::Call(path))
    }

    /// Reads what follows `If`.
    fn condition(&mut self) -> Result<Action, Wrong> {
        let condition = self.expression()?;
        if !self.is_word("goto") {
            self.expect_word("then", "Then")?;
        }
        if *self.peek() != Token::End {
            return self.line_condition(condition);
        }

        let mut branches = vec![(condition, self.block()?)];
        while self.take_word("elseif") {
            let condition = self.expression()?;
            self.expect_word("then", "Then")?;
            branches.push((condition, self.block()?));
        }
        let otherwise = if self.take_word("else") {
            self.block()?
        } else {
            Block::new()
        };
        self.expect_word("end", "End If")?;
        self.expect_word("if", "End If")?;

        Ok(Action::If {
            branches,
            otherwise,
        })
    }

    /// Reads the rest of an `If` in a single line.
    fn line_condition(&mut self, condition: Expression) -> Result<Action, Wrong> {
        let branches = vec![(condition, self.line_block()?)];
        let otherwise = if self.take_word("else") {
            self.line_block()?
        } else {
            Block::new()
        };

        Ok(Action::If {
            branches,
            otherwise,
        })
    }

    /// Reads what follows `Select`.
    fn select(&mut self) -> Result<Action, Wrong> {
        self.expect_word("case", "Case")?;
        let subject = self.expression()?;
        self.expect_end()?;
        while *self.peek() == Token::End && !self.is_done() {
            self.advance();
        }

        let mut cases = Vec::new();
        let mut otherwise = Block::new();
        while self.take_word("case") {
            if self.take_word("else") {
                otherwise = self.block()?;
                break;
            }
            let tests = self.list(Self::test)?;
            cases.push((tests, self.block()?));
        }
        self.expect_word("end", "Case or End Select")?;
        self.expect_word("select", "End Select")?;

        Ok(Action::Select {
            subject,
            cases,
            otherwise,
        })
    }

    /// Reads a part of what follows `Case`.
    fn test(&mut self) -> Result<Test, Wrong> {
        let is_comparison = self.take_word("is");
        for (symbol, operator) in [
            ("=", Binary::Equal),
            ("<>", Binary::Unequal),
            ("<=", Binary::LessOrEqual),
            (">=", Binary::GreaterOrEqual),
            ("<", Binary::Less),
            (">", Binary::Greater),
        ] {
            if self.take_symbol(symbol) {
                return Ok(Test::Compare(operator, self.expression()?));
            }
        }
        if is_comparison {
            return self.expected("comparison");
        }

        let first = self.expression()?;
        if self.take_word("to") {
            Ok(Test::Range(first, self.expression()?))
        } else {
            Ok(Test::Compare(Binary::Equal, first))
        }
    }

    /// Reads what follows `For`.
    fn counter(&mut self) -> Result<Action, Wrong> {
        let variable = self.plain_path()?;
        self.expect_symbol("=")?;
        let from = self.expression()?;
        self.expect_word("to", "To")?;
        let to = self.expression()?;
        let step = if self.take_word("step") {
            Some(self.expression()?)
        } else {
            None
        };

        self.expect_end()?;
        let body = self.block()?;
        let end = self.position();
        self.expect_word("next", "Next")?;
        self.check_next(&variable.parts[0].name.key)?;

        Ok(Action::For {
            variable,
            from,
            to,
            step,
            body,
            end,
        })
    }

    /// Takes the variable after `Next`, if there is one. It has to be that of the loop.
    fn check_next(&mut self, key: &str) -> Result<(), Wrong> {
        if self.is_at_end() {
            return Ok(());
        }
        let position = self.position();

        if self.name()?.key == key {
            Ok(())
        } else {
            wrong(position, "Next without For")
        }
    }

    /// Reads what follows `Do`.
    fn repeat(&mut self) -> Result<Action, Wrong> {
        let before = self.loop_condition()?;
        self.expect_end()?;
        let body = self.block()?;
        let end = self.position();
        self.expect_word("loop", "Loop")?;
        let after = self.loop_condition()?;
        if before.is_some() && after.is_some() {
            return wrong(end, "Only one condition is possible");
        }

        Ok(Action::Loop {
            before,
            body,
            after,
            is_do: true,
            end,
        })
    }

    /// Reads `While` or `Until` with a condition, if there is one.
    fn loop_condition(&mut self) -> Result<Option<Condition>, Wrong> {
        let until = self.is_word("until");
        if !until && !self.is_word("while") {
            return Ok(None);
        }
        self.advance();
        let expression = self.expression()?;

        Ok(Some(Condition { expression, until }))
    }

    /// Reads what follows `While`.
    fn while_loop(&mut self) -> Result<Action, Wrong> {
        let expression = self.expression()?;
        self.expect_end()?;
        let body = self.block()?;
        let end = self.position();
        self.expect_word("wend", "Wend")?;

        Ok(Action::Loop {
            before: Some(Condition {
                expression,
                until: false,
            }),
            body,
            after: None,
            is_do: false,
            end,
        })
    }

    /// Reads what follows `On`.
    fn on(&mut self) -> Result<Action, Wrong> {
        if self.take_word("error") {
            return self.on_error().map(Action::OnError);
        }

        let index = self.expression()?;
        let is_sub = self.take_word("gosub");
        if !is_sub {
            self.expect_word("goto", "GoTo or GoSub")?;
        }

        Ok(Action::Branch {
            index,
            is_sub,
            labels: self.list(Self::target)?,
        })
    }

    /// Reads what follows `On Error`.
    fn on_error(&mut self) -> Result<Handler, Wrong> {
        if self.take_word("resume") {
            self.expect_word("next", "Next")?;
            return Ok(Handler::Next);
        }
        self.expect_word("goto", "GoTo or Resume Next")?;
        let label = self.target()?;

        Ok(if label.name == "0" {
            Handler::Same
        } else {
            Handler::At(label)
        })
    }

    /// Reads what follows `Resume`.
    fn resume(&mut self) -> Result<Action, Wrong> {
        let handler = if self.take_word("next") {
            Handler::Next
        } else if self.is_at_end() {
            Handler::Same
        } else {
            let label = self.target()?;
            if label.name == "0" {
                Handler::Same
            } else {
                Handler::At(label)
            }
        };

        Ok(Action::Resume(handler))
    }

    /// Reads what follows `Exit`.
    fn exit(&mut self) -> Result<Action, Wrong> {
        for (key, exit) in [
            ("for", Exit::For),
            ("do", Exit::Do),
            ("sub", Exit::Sub),
            ("function", Exit::Function),
        ] {
            if self.take_word(key) {
                return Ok(Action::Exit(exit));
            }
        }

        self.expected("For, Do, Sub or Function")
    }

    /// Reads what follows `ReDim`.
    fn redim(&mut self) -> Result<Action, Wrong> {
        let preserve = self.take_word("preserve");
        let arrays = self.list(Self::variable)?;

        Ok(Action::ReDim { preserve, arrays })
    }

    /// Reads what follows `Randomize`.
    fn randomize(&mut self) -> Result<Action, Wrong> {
        let seed = if self.is_at_end() {
            None
        } else {
            Some(self.expression()?)
        };

        Ok(Action::Randomize(seed))
    }

    /// Reads what follows `Debug`.
    fn debug(&mut self) -> Result<Action, Wrong> {
        self.expect_symbol(".")?;
        self.expect_word("print", "Print")?;

        self.print()
    }

    /// Reads what follows `Debug.Print`.
    fn print(&mut self) -> Result<Action, Wrong> {
        Ok(Action::Print(PrintTarget::Debug, self.print_items()?))
    }

    /// Reads what follows any `Print`.
    pub(super) fn print_items(&mut self) -> Result<Vec<PrintItem>, Wrong> {
        let mut items = Vec::new();

        while !self.is_at_end() {
            if self.take_symbol(";") {
                items.push(PrintItem::Nothing);
            } else if self.take_symbol(",") {
                items.push(PrintItem::Column);
            } else if matches!(items.last(), Some(PrintItem::Value(_))) {
                return self.expected("; or ,");
            } else {
                items.push(PrintItem::Value(self.expression()?));
            }
        }

        Ok(items)
    }
}
