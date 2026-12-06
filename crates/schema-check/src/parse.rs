use std::collections::btree_map::Entry;
use std::fmt;
use std::iter::Peekable;
use std::str::CharIndices;

use crate::model::{Field, FieldType, Grant, Permission, RecordType, Schema};

/// Where a schema file stops making sense. It names the line and what was expected there, and
/// quotes only the schema's own keywords and names.
#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// Reads CloudKit's schema language, as `cktool export-schema` writes it and as people write it
/// by hand: keywords in any case, names quoted or bare, `//` and `--` comments, and types and
/// fields in any order.
pub fn parse(text: &str) -> Result<Schema, ParseError> {
    let tokens = tokenize(text)?;
    let mut parser = Parser {
        tokens,
        position: 0,
    };

    parser.schema()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    Quoted(String),
    Punct(char),
}

impl fmt::Display for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Word(word) => write!(formatter, "`{word}`"),
            Self::Quoted(name) => write!(formatter, "`\"{name}\"`"),
            Self::Punct(punct) => write!(formatter, "`{punct}`"),
        }
    }
}

struct Located {
    token: Token,
    line: usize,
}

fn tokenize(text: &str) -> Result<Vec<Located>, ParseError> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    let mut line = 1;

    while let Some((start, c)) = chars.next() {
        let starts_comment = matches!(
            (c, chars.peek()),
            ('/', Some((_, '/'))) | ('-', Some((_, '-')))
        );

        if c.is_whitespace() {
            line += usize::from(c == '\n');
        } else if starts_comment {
            skip_to_line_end(&mut chars);
        } else if c == '"' {
            let name = quoted(text, start, &mut chars).ok_or_else(|| ParseError {
                line,
                message: "a quoted name has no closing `\"`".to_owned(),
            })?;
            tokens.push(Located {
                token: Token::Quoted(name),
                line,
            });
        } else if is_word_char(c) {
            let word = word(text, start, &mut chars);
            tokens.push(Located {
                token: Token::Word(word),
                line,
            });
        } else if "(),;<>".contains(c) {
            tokens.push(Located {
                token: Token::Punct(c),
                line,
            });
        } else {
            return Err(ParseError {
                line,
                message: format!("`{c}` isn't part of CloudKit's schema language"),
            });
        }
    }

    Ok(tokens)
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn skip_to_line_end(chars: &mut Peekable<CharIndices<'_>>) {
    while chars.next_if(|&(_, c)| c != '\n').is_some() {}
}

fn quoted(text: &str, start: usize, chars: &mut Peekable<CharIndices<'_>>) -> Option<String> {
    for (end, c) in chars.by_ref() {
        if c == '\n' {
            return None;
        }

        if c == '"' {
            return Some(text[start + 1..end].to_owned());
        }
    }

    None
}

fn word(text: &str, start: usize, chars: &mut Peekable<CharIndices<'_>>) -> String {
    let mut end = start + 1;

    while let Some((index, c)) = chars.next_if(|&(_, c)| is_word_char(c)) {
        end = index + c.len_utf8();
    }

    text[start..end].to_owned()
}

struct Parser {
    tokens: Vec<Located>,
    position: usize,
}

impl Parser {
    fn schema(&mut self) -> Result<Schema, ParseError> {
        self.keyword("DEFINE")?;
        self.keyword("SCHEMA")?;

        let mut schema = Schema::default();

        while self.peek().is_some() {
            if self.next_is_keyword("CREATE") {
                self.keyword("CREATE")?;
                self.keyword("ROLE")?;
                let role = self.name("a role name")?;
                self.punct(';')?;
                schema.roles.insert(role);
            } else if self.next_is_keyword("RECORD") {
                let line = self.line();
                let (name, record_type) = self.record_type()?;
                let message = format!("record type `{name}` is defined twice");

                let Entry::Vacant(slot) = schema.record_types.entry(name) else {
                    return Err(ParseError { line, message });
                };
                slot.insert(record_type);
            } else {
                return Err(self.unexpected("`RECORD TYPE` or `CREATE ROLE`"));
            }
        }

        Ok(schema)
    }

    fn record_type(&mut self) -> Result<(String, RecordType), ParseError> {
        self.keyword("RECORD")?;
        self.keyword("TYPE")?;
        let name = self.name("a record type's name")?;
        self.punct('(')?;

        let mut record_type = RecordType::default();

        loop {
            if self.next_is_keyword("GRANT") {
                self.grants(&mut record_type)?;
            } else {
                let line = self.line();
                let field_name = self.name("a field or `GRANT`")?;
                let field = self.field()?;
                let message = format!("field `{field_name}` is listed twice in `{name}`");

                let Entry::Vacant(slot) = record_type.fields.entry(field_name) else {
                    return Err(ParseError { line, message });
                };
                slot.insert(field);
            }

            let is_last_item = self.next_is_punct(')');
            if is_last_item {
                break;
            }

            self.punct(',')?;
        }

        self.punct(')')?;
        self.punct(';')?;

        Ok((name, record_type))
    }

    /// `GRANT READ, WRITE TO role` grants each permission listed to one role.
    fn grants(&mut self, record_type: &mut RecordType) -> Result<(), ParseError> {
        self.keyword("GRANT")?;

        let mut permissions = vec![self.permission()?];

        while !self.next_is_keyword("TO") {
            self.punct(',')?;
            permissions.push(self.permission()?);
        }

        self.keyword("TO")?;
        let role = self.name("a role name")?;

        for permission in permissions {
            record_type.grants.insert(Grant {
                permission,
                role: role.clone(),
            });
        }

        Ok(())
    }

    fn permission(&mut self) -> Result<Permission, ParseError> {
        let permission = match self.peek() {
            Some(Token::Word(word)) if word.eq_ignore_ascii_case("CREATE") => Permission::Create,
            Some(Token::Word(word)) if word.eq_ignore_ascii_case("READ") => Permission::Read,
            Some(Token::Word(word)) if word.eq_ignore_ascii_case("WRITE") => Permission::Write,
            _ => return Err(self.unexpected("`READ`, `WRITE` or `CREATE`")),
        };
        self.position += 1;

        Ok(permission)
    }

    fn field(&mut self) -> Result<Field, ParseError> {
        let encrypted = self.next_is_keyword("ENCRYPTED");
        if encrypted {
            self.position += 1;
        }

        let mut field = Field {
            field_type: self.field_type()?,
            encrypted,
            queryable: false,
            sortable: false,
            searchable: false,
        };

        loop {
            if self.next_is_keyword("QUERYABLE") {
                field.queryable = true;
            } else if self.next_is_keyword("SORTABLE") {
                field.sortable = true;
            } else if self.next_is_keyword("SEARCHABLE") {
                field.searchable = true;
            } else {
                break;
            }
            self.position += 1;
        }

        Ok(field)
    }

    fn field_type(&mut self) -> Result<FieldType, ParseError> {
        let Some(Token::Word(word)) = self.peek() else {
            return Err(self.unexpected("a field type"));
        };

        let field_type = match word.to_ascii_uppercase().as_str() {
            "ASSET" => FieldType::Asset,
            "BYTES" => FieldType::Bytes,
            "DOUBLE" => FieldType::Double,
            "INT64" => FieldType::Int64,
            "LOCATION" => FieldType::Location,
            "REFERENCE" => FieldType::Reference,
            "STRING" => FieldType::String,
            "TIMESTAMP" => FieldType::Timestamp,
            "LIST" => {
                self.position += 1;
                self.punct('<')?;
                let element = self.field_type()?;
                self.punct('>')?;

                return Ok(FieldType::List(Box::new(element)));
            }
            _ => return Err(self.unexpected("a field type")),
        };
        self.position += 1;

        Ok(field_type)
    }

    fn name(&mut self, expected: &str) -> Result<String, ParseError> {
        let name = match self.peek() {
            Some(Token::Word(name) | Token::Quoted(name)) => name.clone(),
            _ => return Err(self.unexpected(expected)),
        };
        self.position += 1;

        Ok(name)
    }

    fn keyword(&mut self, keyword: &str) -> Result<(), ParseError> {
        if !self.next_is_keyword(keyword) {
            return Err(self.unexpected(&format!("`{keyword}`")));
        }
        self.position += 1;

        Ok(())
    }

    fn punct(&mut self, punct: char) -> Result<(), ParseError> {
        if !self.next_is_punct(punct) {
            return Err(self.unexpected(&format!("`{punct}`")));
        }
        self.position += 1;

        Ok(())
    }

    fn next_is_keyword(&self, keyword: &str) -> bool {
        matches!(self.peek(), Some(Token::Word(word)) if word.eq_ignore_ascii_case(keyword))
    }

    fn next_is_punct(&self, punct: char) -> bool {
        self.peek() == Some(&Token::Punct(punct))
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position).map(|located| &located.token)
    }

    /// The line of the next token, or of the last one once the file has run out.
    fn line(&self) -> usize {
        self.tokens
            .get(self.position)
            .or_else(|| self.tokens.last())
            .map_or(1, |located| located.line)
    }

    fn unexpected(&self, expected: &str) -> ParseError {
        let found = self.peek().map_or_else(
            || "the end of the file".to_owned(),
            |token| token.to_string(),
        );

        ParseError {
            line: self.line(),
            message: format!("expected {expected}, found {found}"),
        }
    }
}
