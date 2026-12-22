//! Splits decoded `.ma` text into statements of tokens.
//!
//! A `.ma` file is a list of MEL commands, each ending with `;`. Tokens are:
//! - quoted strings, with `\"`, `\\`, `\n`, `\t` and `\r` escapes. Maya splits
//!   long strings as `"abc" + "def"`, sometimes inside `( ... )`; such pieces
//!   are joined into one string.
//! - bare words: everything else up to whitespace, `;` or `"` (command names,
//!   flags, numbers, `yes`/`no`, `f`/`mu` in polyFaces data, ...).
//!
//! `//` and `/* */` comments are skipped when they start a token. Both LF and
//! CRLF line endings are accepted.

use crate::error::{Error, Result, excerpt};

/// One token and the line it starts on (1-based).
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// Unquoted text.
    Bare(String),
    /// Quoted string with escapes resolved and `+` pieces joined.
    Str(String),
}

/// A command and its arguments, up to (not including) the `;`.
#[derive(Debug, Clone, PartialEq)]
pub struct RawStatement {
    /// Line of the command name.
    pub line: u32,
    pub name: String,
    pub args: Vec<Token>,
}

/// Splits `text` into statements.
pub fn statements(text: &str) -> Result<Vec<RawStatement>> {
    let mut lexer = Lexer::new(text);
    let mut out = Vec::new();
    let mut current: Vec<Token> = Vec::new();
    loop {
        match lexer.next_token()? {
            Some(Item::Token(token)) => current.push(token),
            Some(Item::Semicolon) => {
                if let Some(statement) = finish(std::mem::take(&mut current))? {
                    out.push(statement);
                }
            }
            None => break,
        }
    }
    if let Some(first) = current.first() {
        return Err(Error::Parse {
            line: first.line,
            message: "statement is not terminated by ';'".into(),
        });
    }
    Ok(out)
}

fn finish(tokens: Vec<Token>) -> Result<Option<RawStatement>> {
    let mut tokens = tokens.into_iter();
    let Some(first) = tokens.next() else {
        return Ok(None); // empty statement such as `;;`
    };
    match first.kind {
        TokenKind::Bare(name) => Ok(Some(RawStatement {
            line: first.line,
            name,
            args: tokens.collect(),
        })),
        TokenKind::Str(s) => Err(Error::Parse {
            line: first.line,
            message: format!("expected a command name, found string {:?}", excerpt(&s)),
        }),
    }
}

enum Item {
    Token(Token),
    Semicolon,
}

struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: u32,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        // Skip a UTF-8 byte order mark if decoding kept one.
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0,
            line: 1,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
        }
        Some(b)
    }

    /// Skips whitespace and comments.
    fn skip_trivia(&mut self) -> Result<()> {
        loop {
            match (self.peek(), self.peek_at(1)) {
                (Some(b), _) if b.is_ascii_whitespace() => {
                    self.bump();
                }
                (Some(b'/'), Some(b'/')) => {
                    while let Some(b) = self.peek() {
                        if b == b'\n' {
                            break;
                        }
                        self.bump();
                    }
                }
                (Some(b'/'), Some(b'*')) => {
                    let line = self.line;
                    self.pos += 2;
                    loop {
                        match (self.peek(), self.peek_at(1)) {
                            (Some(b'*'), Some(b'/')) => {
                                self.pos += 2;
                                break;
                            }
                            (Some(_), _) => {
                                self.bump();
                            }
                            (None, _) => {
                                return Err(Error::Parse {
                                    line,
                                    message: "unterminated /* comment".into(),
                                });
                            }
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn next_token(&mut self) -> Result<Option<Item>> {
        self.skip_trivia()?;
        let line = self.line;
        let Some(b) = self.peek() else {
            return Ok(None);
        };
        let kind = match b {
            b';' => {
                self.bump();
                return Ok(Some(Item::Semicolon));
            }
            b'"' => TokenKind::Str(self.string()?),
            b'(' => match self.parenthesized_string()? {
                Some(s) => TokenKind::Str(s),
                None => TokenKind::Bare(self.bare()),
            },
            _ => TokenKind::Bare(self.bare()),
        };
        Ok(Some(Item::Token(Token { kind, line })))
    }

    fn bare(&mut self) -> String {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() || b == b';' || b == b'"' {
                break;
            }
            self.bump();
        }
        self.text[start..self.pos].to_string()
    }

    /// Reads `( "..." + "..." )`, which Maya writes for long strings such as
    /// script node bodies. Returns `None` (cursor unchanged) when the `(` does
    /// not start a string.
    fn parenthesized_string(&mut self) -> Result<Option<String>> {
        let (save_pos, save_line) = (self.pos, self.line);
        let line = self.line;
        self.bump(); // (
        self.skip_trivia()?;
        if self.peek() != Some(b'"') {
            self.pos = save_pos;
            self.line = save_line;
            return Ok(None);
        }
        let s = self.string()?;
        self.skip_trivia()?;
        if self.peek() != Some(b')') {
            return Err(Error::Parse {
                line,
                message: "expected ')' after a parenthesized string".into(),
            });
        }
        self.bump(); // )
        Ok(Some(s))
    }

    /// Reads a quoted string and any `+ "..."` continuations.
    fn string(&mut self) -> Result<String> {
        let mut out = String::new();
        loop {
            self.quoted(&mut out)?;
            // Look for `+ "` after optional whitespace and comments.
            let (save_pos, save_line) = (self.pos, self.line);
            self.skip_trivia()?;
            if self.peek() == Some(b'+') {
                self.bump();
                self.skip_trivia()?;
                if self.peek() == Some(b'"') {
                    continue;
                }
            }
            self.pos = save_pos;
            self.line = save_line;
            return Ok(out);
        }
    }

    /// Reads one `"..."` (the cursor is on the opening quote) and appends its content.
    fn quoted(&mut self, out: &mut String) -> Result<()> {
        let line = self.line;
        self.bump(); // opening quote
        let mut start = self.pos;
        loop {
            match self.peek() {
                None => {
                    return Err(Error::Parse {
                        line,
                        message: "unterminated string".into(),
                    });
                }
                Some(b'"') => {
                    out.push_str(&self.text[start..self.pos]);
                    self.bump();
                    return Ok(());
                }
                Some(b'\\') => {
                    out.push_str(&self.text[start..self.pos]);
                    self.bump();
                    match self.peek() {
                        Some(b'n') => out.push('\n'),
                        Some(b't') => out.push('\t'),
                        Some(b'r') => out.push('\r'),
                        Some(b'"') => out.push('"'),
                        Some(b'\\') => out.push('\\'),
                        // Unknown escape: keep it as written. The next byte is
                        // copied with the following run, so multi-byte
                        // characters stay intact.
                        _ => {
                            out.push('\\');
                            start = self.pos;
                            continue;
                        }
                    }
                    self.bump();
                    start = self.pos;
                }
                Some(_) => {
                    self.bump();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare(s: &str, line: u32) -> Token {
        Token {
            kind: TokenKind::Bare(s.into()),
            line,
        }
    }

    fn string(s: &str, line: u32) -> Token {
        Token {
            kind: TokenKind::Str(s.into()),
            line,
        }
    }

    #[test]
    fn splits_statements_and_tokens_with_lines() {
        let s = statements(
            "createNode transform -n \"a\";\n\tsetAttr \".t\" -type \"double3\" 1 -2.5 3e-05 ;\n",
        )
        .unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].name, "createNode");
        assert_eq!(s[0].line, 1);
        assert_eq!(
            s[0].args,
            vec![bare("transform", 1), bare("-n", 1), string("a", 1)]
        );
        assert_eq!(s[1].line, 2);
        assert_eq!(s[1].args.last(), Some(&bare("3e-05", 2)));
    }

    #[test]
    fn values_may_span_lines_and_crlf() {
        let s =
            statements("setAttr -s 2 \".x\"\r\n\t\t 1 2\r\n\t\t 3;\r\nselect -ne :time1;").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].args.last(), Some(&bare("3", 3)));
        assert_eq!(s[1].line, 4);
    }

    #[test]
    fn skips_comments() {
        let text =
            "//Maya ASCII 2026 scene\n// End;\n/* block; \n comment */ requires maya \"2026\";";
        let s = statements(text).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].name, "requires");
        assert_eq!(s[0].line, 4);
    }

    #[test]
    fn resolves_escapes_and_keeps_semicolons_in_strings() {
        let s = statements(r#"fileInfo "k" "a\"b\\c\nd\te;f\q";"#).unwrap();
        assert_eq!(s[0].args[1], string("a\"b\\c\nd\te;f\\q", 1));
    }

    #[test]
    fn joins_plus_continued_strings() {
        let s =
            statements("setAttr \".b\" -type \"string\" \"abc\"\n\t\t+ \"def\"\n\t\t+ \"ghi\";")
                .unwrap();
        assert_eq!(s[0].args.last(), Some(&string("abcdefghi", 1)));
    }

    #[test]
    fn reads_parenthesized_strings() {
        let s = statements(
            "setAttr \".b\" -type \"string\" (\n\t\t\"abc\" \n\t\t+ \"def\" );\nselect -ne :time1;",
        )
        .unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].args.last(), Some(&string("abcdef", 1)));
        assert_eq!(s[1].line, 4);

        let err = statements("setAttr \".b\" -type \"string\" (\"abc\";").unwrap_err();
        assert!(matches!(err, Error::Parse { line: 1, .. }), "{err}");

        // A `(` that does not start a string stays a bare word.
        let s = statements("foo (1);").unwrap();
        assert_eq!(s[0].args, vec![bare("(1)", 1)]);
    }

    #[test]
    fn keeps_non_ascii_text() {
        let s = statements("fileInfo \"path\" \"テクスチャ/肌\\é.png\";").unwrap();
        assert_eq!(s[0].args[1], string("テクスチャ/肌\\é.png", 1));
    }

    #[test]
    fn errors_report_the_starting_line() {
        let err = statements("requires maya \"2026\";\nfileInfo \"a\" \"b\n\n").unwrap_err();
        assert!(matches!(err, Error::Parse { line: 2, .. }), "{err}");

        let err = statements("requires maya \"2026\";\n\ncreateNode mesh -n \"x\"\n").unwrap_err();
        assert!(matches!(err, Error::Parse { line: 3, .. }), "{err}");

        let err = statements("\"oops\";").unwrap_err();
        assert!(matches!(err, Error::Parse { line: 1, .. }), "{err}");
    }

    #[test]
    fn empty_statements_are_ignored() {
        assert!(statements(" ; ;\n").unwrap().is_empty());
    }
}
