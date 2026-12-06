//! Reads the literals in a Swift manifest, like Tuist's `Project.swift`, without compiling it: calls
//! with their labelled arguments, arrays, dictionaries, strings and member names. Anything else,
//! like an operator, a closure or a chained call, reads as [`Expr::Other`], so a value built by
//! code is never mistaken for the literal it starts with.

use sync_bench_kit::files::MAX_NESTING;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Expr {
    Str(String),
    Bool(bool),
    List(Vec<Expr>),
    Dict(Vec<(Expr, Expr)>),
    /// `.name` or `Type.name`, by its last name.
    Member(String),
    /// A bare identifier, like a constant declared elsewhere in the file.
    Name(String),
    /// `name(…)`, `.name(…)` or `Type.name(…)`, by its last name.
    Call {
        name: String,
        args: Vec<(Option<String>, Expr)>,
    },
    Other,
}

impl Expr {
    pub(crate) fn arg(&self, label: &str) -> Option<&Expr> {
        let Expr::Call { args, .. } = self else {
            return None;
        };

        args.iter()
            .find(|(name, _)| name.as_deref() == Some(label))
            .map(|(_, value)| value)
    }

    pub(crate) fn first_arg(&self) -> Option<&Expr> {
        match self {
            Expr::Call { args, .. } => args.first().map(|(_, value)| value),
            _ => None,
        }
    }

    pub(crate) fn is_call(&self, names: &[&str]) -> bool {
        matches!(self, Expr::Call { name, .. } if names.contains(&name.as_str()))
    }
}

/// Every `let` or `var` in the file with the value it's given, in the file's order.
pub(crate) fn bindings(source: &str) -> Result<Vec<(String, Expr)>, String> {
    let mut parser = Parser {
        tokens: tokens(source)?,
        at: 0,
    };
    let mut found = Vec::new();

    while let Some(token) = parser.next() {
        let is_binding = matches!(&token, Token::Ident(word) if word == "let" || word == "var");
        if !is_binding {
            continue;
        }

        let Some(Token::Ident(name)) = parser.next() else {
            continue;
        };

        let has_value = parser.skip_to_assignment();
        if has_value {
            found.push((name, parser.expr(0)?));
        }
    }

    Ok(found)
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Str(String),
    Ident(String),
    Punct(char),
}

const OPERATORS: &[char] = &[
    '+', '-', '*', '/', '?', '!', '=', '<', '>', '|', '&', '%', '^',
];

fn tokens(source: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut at = 0;

    while let Some(&c) = chars.get(at) {
        let next = chars.get(at + 1).copied();

        if c.is_whitespace() {
            at += 1;
        } else if c == '/' && next == Some('/') {
            while chars.get(at).is_some_and(|&c| c != '\n') {
                at += 1;
            }
        } else if c == '/' && next == Some('*') {
            at = block_comment_end(&chars, at)?;
        } else if c == '"' {
            let (string, end) = string(&chars, at)?;
            tokens.push(Token::Str(string));
            at = end;
        } else if c.is_alphanumeric() || c == '_' {
            let start = at;
            while chars
                .get(at)
                .is_some_and(|&c| c.is_alphanumeric() || c == '_')
            {
                at += 1;
            }
            tokens.push(Token::Ident(chars[start..at].iter().collect()));
        } else {
            tokens.push(Token::Punct(c));
            at += 1;
        }
    }

    Ok(tokens)
}

/// Swift's block comments nest.
fn block_comment_end(chars: &[char], start: usize) -> Result<usize, String> {
    let mut depth = 0usize;
    let mut at = start;

    while at + 1 < chars.len() {
        match (chars[at], chars[at + 1]) {
            ('/', '*') => {
                depth += 1;
                at += 2;
            }
            ('*', '/') => {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return Ok(at);
                }
            }
            _ => at += 1,
        }
    }

    Err("a /* comment is never closed".into())
}

/// A string literal's text and the index after it. Escapes other than `\"` and `\\` are kept as
/// written, so an interpolated string keeps its `\(` and never reads as a plain ID.
fn string(chars: &[char], start: usize) -> Result<(String, usize), String> {
    let is_multiline = chars.get(start..start + 3) == Some(&['"', '"', '"']);
    let quote_len = if is_multiline { 3 } else { 1 };
    let mut text = String::new();
    let mut at = start + quote_len;

    while let Some(&c) = chars.get(at) {
        let closes = if is_multiline {
            chars.get(at..at + 3) == Some(&['"', '"', '"'])
        } else {
            c == '"'
        };
        if closes {
            return Ok((text, at + quote_len));
        }

        if c == '\n' && !is_multiline {
            break;
        }

        if c == '\\' {
            match chars.get(at + 1) {
                Some(&escaped @ ('"' | '\\')) => text.push(escaped),
                Some(&other) => {
                    text.push('\\');
                    text.push(other);
                }
                None => break,
            }
            at += 2;
            continue;
        }

        text.push(c);
        at += 1;
    }

    Err("a string literal is never closed".into())
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn peek_second(&self) -> Option<&Token> {
        self.tokens.get(self.at + 1)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn is_punct(&self, c: char) -> bool {
        self.peek() == Some(&Token::Punct(c))
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.is_punct(c) {
            self.at += 1;
            return Ok(());
        }

        Err(format!("expected `{c}` at token {}", self.at))
    }

    /// Moves past a type annotation to the `=` of `let name: Type = value`, stopping at the next
    /// declaration when the binding has no value.
    fn skip_to_assignment(&mut self) -> bool {
        while let Some(token) = self.peek() {
            match token {
                Token::Punct('=') => {
                    self.at += 1;
                    return true;
                }
                Token::Punct(':' | '.' | '<' | '>' | '?' | '!' | '[' | ']' | ',') => self.at += 1,
                Token::Ident(word) if word != "let" && word != "var" => self.at += 1,
                _ => return false,
            }
        }

        false
    }

    fn expr(&mut self, depth: usize) -> Result<Expr, String> {
        if depth > MAX_NESTING {
            return Err(format!("its values nest deeper than {MAX_NESTING} levels"));
        }

        let primary = self.primary(depth)?;

        let is_chained = self.is_punct('.');
        let is_operated = matches!(self.peek(), Some(Token::Punct(c)) if OPERATORS.contains(c));
        if is_chained || is_operated {
            self.skip_rest();
            return Ok(Expr::Other);
        }

        Ok(primary)
    }

    fn primary(&mut self, depth: usize) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Str(text)) => Ok(Expr::Str(text)),
            Some(Token::Ident(word)) if word == "true" || word == "false" => {
                Ok(Expr::Bool(word == "true"))
            }
            Some(Token::Ident(word)) if word.starts_with(|c: char| c.is_ascii_digit()) => {
                Ok(Expr::Other)
            }
            Some(Token::Ident(word)) => self.path(word, false, depth),
            Some(Token::Punct('.')) => match self.next() {
                Some(Token::Ident(word)) => self.path(word, true, depth),
                _ => Ok(Expr::Other),
            },
            Some(Token::Punct('[')) => self.collection(depth),
            Some(Token::Punct(open @ ('(' | '{'))) => {
                self.skip_balanced(open);
                Ok(Expr::Other)
            }
            _ => Ok(Expr::Other),
        }
    }

    /// `name`, `Type.name` or `.name`, called when a `(` follows.
    fn path(&mut self, first: String, dotted: bool, depth: usize) -> Result<Expr, String> {
        let mut name = first;
        let mut has_dot = dotted;

        while self.is_punct('.') && matches!(self.peek_second(), Some(Token::Ident(_))) {
            self.at += 1;
            if let Some(Token::Ident(word)) = self.next() {
                name = word;
            }
            has_dot = true;
        }

        if self.is_punct('(') {
            self.at += 1;
            let args = self.args(depth + 1)?;
            return Ok(Expr::Call { name, args });
        }

        if has_dot {
            Ok(Expr::Member(name))
        } else {
            Ok(Expr::Name(name))
        }
    }

    fn args(&mut self, depth: usize) -> Result<Vec<(Option<String>, Expr)>, String> {
        let mut args = Vec::new();

        while !self.is_punct(')') {
            let label = match (self.peek(), self.peek_second()) {
                (Some(Token::Ident(word)), Some(Token::Punct(':'))) => Some(word.clone()),
                _ => None,
            };
            if label.is_some() {
                self.at += 2;
            }

            args.push((label, self.expr(depth)?));

            if !self.is_punct(')') {
                self.expect(',')?;
            }
        }

        self.expect(')')?;
        Ok(args)
    }

    /// An array or a dictionary literal, after its `[`.
    fn collection(&mut self, depth: usize) -> Result<Expr, String> {
        if self.is_punct(']') {
            self.at += 1;
            return Ok(Expr::List(vec![]));
        }

        let is_empty_dict = self.is_punct(':') && self.peek_second() == Some(&Token::Punct(']'));
        if is_empty_dict {
            self.at += 2;
            return Ok(Expr::Dict(vec![]));
        }

        let mut items = Vec::new();
        let mut entries = Vec::new();

        while !self.is_punct(']') {
            let item = self.expr(depth + 1)?;

            if self.is_punct(':') {
                self.at += 1;
                entries.push((item, self.expr(depth + 1)?));
            } else {
                items.push(item);
            }

            if !self.is_punct(']') {
                self.expect(',')?;
            }
        }

        self.expect(']')?;

        if entries.is_empty() {
            Ok(Expr::List(items))
        } else {
            Ok(Expr::Dict(entries))
        }
    }

    /// Moves past the rest of an expression doctor doesn't read, to the `,` or closing bracket
    /// that ends it.
    fn skip_rest(&mut self) {
        while let Some(token) = self.peek() {
            match token {
                Token::Punct(',' | ')' | ']' | '}' | ':') => return,
                Token::Punct(open @ ('(' | '[' | '{')) => {
                    let open = *open;
                    self.at += 1;
                    self.skip_balanced(open);
                }
                _ => self.at += 1,
            }
        }
    }

    /// Moves past everything up to the bracket closing `open`, which has just been read.
    fn skip_balanced(&mut self, open: char) {
        let close = match open {
            '(' => ')',
            '[' => ']',
            _ => '}',
        };
        let mut depth = 1usize;

        while let Some(token) = self.next() {
            if token == Token::Punct(open) {
                depth += 1;
            } else if token == Token::Punct(close) {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Expr, bindings};

    fn only(source: &str) -> Expr {
        let mut found = bindings(source).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0).1
    }

    #[test]
    fn a_call_keeps_its_labels_and_literals() {
        let value = only(
            r#"let t: Target = .target(name: "App", destinations: [.iPhone], info: ["A": ["b"]])"#,
        );

        assert_eq!(value.arg("name"), Some(&Expr::Str("App".into())));
        assert_eq!(
            value.arg("destinations"),
            Some(&Expr::List(vec![Expr::Member("iPhone".into())]))
        );
        assert_eq!(
            value.arg("info"),
            Some(&Expr::Dict(vec![(
                Expr::Str("A".into()),
                Expr::List(vec![Expr::Str("b".into())])
            )]))
        );
    }

    #[test]
    fn a_value_built_by_code_reads_as_other() {
        assert_eq!(only(r#"let id = "iCloud." + suffix"#), Expr::Other);
        assert_eq!(
            only(r#"let s = ["A": "b"].merging(other) { $1 }"#),
            Expr::Other
        );
    }

    #[test]
    fn an_interpolated_string_keeps_its_interpolation() {
        assert_eq!(
            only(r#"let id = "iCloud.\(name)""#),
            Expr::Str(r"iCloud.\(name)".into())
        );
    }

    #[test]
    fn comments_and_declarations_without_values_are_skipped() {
        let found = bindings(
            "/* a /* nested */ comment */\n// let ignored = 1\nlet a: String\nlet b = \"x\"\n",
        )
        .unwrap_or_else(|error| panic!("{error}"));

        assert_eq!(found, vec![("b".to_owned(), Expr::Str("x".into()))]);
    }

    #[test]
    fn nesting_past_the_limit_is_refused() {
        let source = format!("let a = {}{}", "[".repeat(1_000), "]".repeat(1_000));

        assert!(bindings(&source).is_err());
    }
}
