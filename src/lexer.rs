use crate::error::Error;
use crate::token::{Token, TokenKind};

pub fn lex(source: &str) -> Result<Vec<Token>, Error> {
    Lexer::new(source).run()
}

struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
}

impl Lexer {
    fn new(source: &str) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
        }
        Some(ch)
    }

    fn matches(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn skip_trivia(&mut self) -> Result<(), Error> {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r' | '\n') => {
                    self.advance();
                }
                Some('/') if self.peek_next() == Some('/') => {
                    while let Some(ch) = self.peek() {
                        if ch == '\n' {
                            break;
                        }
                        self.advance();
                    }
                }
                Some('/') if self.peek_next() == Some('*') => {
                    let start_line = self.line;
                    self.advance();
                    self.advance();
                    let mut closed = false;
                    while let Some(ch) = self.advance() {
                        if ch == '*' && self.peek() == Some('/') {
                            self.advance();
                            closed = true;
                            break;
                        }
                    }
                    if !closed {
                        return Err(Error::new(start_line, "Unterminated block comment"));
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn run(mut self) -> Result<Vec<Token>, Error> {
        let mut tokens = Vec::new();

        loop {
            self.skip_trivia()?;
            let line = self.line;
            let Some(ch) = self.peek() else {
                tokens.push(Token {
                    kind: TokenKind::Eof,
                    line,
                });
                return Ok(tokens);
            };

            let kind = match ch {
                '(' => {
                    self.advance();
                    TokenKind::LeftParen
                }
                ')' => {
                    self.advance();
                    TokenKind::RightParen
                }
                '{' => {
                    self.advance();
                    TokenKind::LeftBrace
                }
                '}' => {
                    self.advance();
                    TokenKind::RightBrace
                }
                '[' => {
                    self.advance();
                    TokenKind::LeftBracket
                }
                ']' => {
                    self.advance();
                    TokenKind::RightBracket
                }
                ',' => {
                    self.advance();
                    TokenKind::Comma
                }
                ';' => {
                    self.advance();
                    TokenKind::Semicolon
                }
                ':' => {
                    self.advance();
                    TokenKind::Colon
                }
                '.' => {
                    self.advance();
                    if self.matches('.') {
                        if self.matches('=') {
                            TokenKind::DotDotEqual
                        } else {
                            TokenKind::DotDot
                        }
                    } else {
                        TokenKind::Dot
                    }
                }
                '+' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::PlusEqual
                    } else {
                        TokenKind::Plus
                    }
                }
                '-' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::MinusEqual
                    } else {
                        TokenKind::Minus
                    }
                }
                '*' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::StarEqual
                    } else {
                        TokenKind::Star
                    }
                }
                '/' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::SlashEqual
                    } else {
                        TokenKind::Slash
                    }
                }
                '%' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::PercentEqual
                    } else {
                        TokenKind::Percent
                    }
                }
                '!' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::BangEqual
                    } else {
                        TokenKind::Bang
                    }
                }
                '=' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::EqualEqual
                    } else {
                        TokenKind::Equal
                    }
                }
                '<' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::LessEqual
                    } else {
                        TokenKind::Less
                    }
                }
                '>' => {
                    self.advance();
                    if self.matches('=') {
                        TokenKind::GreaterEqual
                    } else {
                        TokenKind::Greater
                    }
                }
                '&' => {
                    self.advance();
                    if self.matches('&') {
                        TokenKind::AndAnd
                    } else {
                        return Err(Error::new(
                            line,
                            "Unexpected character '&' (did you mean '&&'?)",
                        ));
                    }
                }
                '|' => {
                    self.advance();
                    if self.matches('|') {
                        TokenKind::OrOr
                    } else {
                        return Err(Error::new(
                            line,
                            "Unexpected character '|' (did you mean '||'?)",
                        ));
                    }
                }
                '"' => self.lex_string(line)?,
                c if c.is_ascii_digit() => self.lex_number(line)?,
                c if is_ident_start(c) => self.lex_identifier(),
                other => {
                    return Err(Error::new(line, format!("Unexpected character '{other}'")));
                }
            };

            tokens.push(Token { kind, line });
        }
    }

    fn lex_string(&mut self, start_line: usize) -> Result<TokenKind, Error> {
        self.advance(); // opening quote
        let mut value = String::new();

        loop {
            match self.advance() {
                None => return Err(Error::new(start_line, "Unterminated string")),
                Some('"') => return Ok(TokenKind::Str(value)),
                Some('\\') => match self.advance() {
                    Some('n') => value.push('\n'),
                    Some('t') => value.push('\t'),
                    Some('r') => value.push('\r'),
                    Some('"') => value.push('"'),
                    Some('\\') => value.push('\\'),
                    Some(other) => {
                        return Err(Error::new(
                            self.line,
                            format!("Unknown escape sequence '\\{other}'"),
                        ));
                    }
                    None => return Err(Error::new(start_line, "Unterminated string")),
                },
                Some(ch) => value.push(ch),
            }
        }
    }

    fn lex_number(&mut self, line: usize) -> Result<TokenKind, Error> {
        if self.peek() == Some('0') && matches!(self.peek_next(), Some('x' | 'X')) {
            self.advance();
            self.advance();
            let start = self.pos;
            while self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                self.advance();
            }
            if self.pos == start {
                return Err(Error::new(line, "Expected hex digits after '0x'"));
            }
            let text: String = self.chars[start..self.pos].iter().collect();
            let value = u64::from_str_radix(&text, 16)
                .map_err(|_| Error::new(line, format!("Invalid hex number '0x{text}'")))?;
            return Ok(TokenKind::Number(value as f64));
        }

        let start = self.pos;

        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.advance();
        }

        if self.peek() == Some('.') && self.peek_next().is_some_and(|c| c.is_ascii_digit()) {
            self.advance();
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.advance();
            }
        }

        let text: String = self.chars[start..self.pos].iter().collect();
        let value = text
            .parse::<f64>()
            .map_err(|_| Error::new(line, format!("Invalid number '{text}'")))?;

        Ok(TokenKind::Number(value))
    }

    fn lex_identifier(&mut self) -> TokenKind {
        let start = self.pos;

        while self.peek().is_some_and(is_ident_continue) {
            self.advance();
        }

        let text: String = self.chars[start..self.pos].iter().collect();
        match text.as_str() {
            "let" => TokenKind::Let,
            "fn" => TokenKind::Fn,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "in" => TokenKind::In,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "return" => TokenKind::Return,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "nil" => TokenKind::Nil,
            _ => TokenKind::Identifier(text),
        }
    }
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        lex(source).unwrap().into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn lexes_arithmetic_and_keywords() {
        assert_eq!(
            kinds("let x = 1 + 2.5 * 3; // comment\nwhile x >= 0 { x = x - 1; }"),
            vec![
                TokenKind::Let,
                TokenKind::Identifier("x".into()),
                TokenKind::Equal,
                TokenKind::Number(1.0),
                TokenKind::Plus,
                TokenKind::Number(2.5),
                TokenKind::Star,
                TokenKind::Number(3.0),
                TokenKind::Semicolon,
                TokenKind::While,
                TokenKind::Identifier("x".into()),
                TokenKind::GreaterEqual,
                TokenKind::Number(0.0),
                TokenKind::LeftBrace,
                TokenKind::Identifier("x".into()),
                TokenKind::Equal,
                TokenKind::Identifier("x".into()),
                TokenKind::Minus,
                TokenKind::Number(1.0),
                TokenKind::Semicolon,
                TokenKind::RightBrace,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_strings_with_escapes() {
        assert_eq!(
            kinds(r#""hi\n\"kyu\"""#),
            vec![TokenKind::Str("hi\n\"kyu\"".into()), TokenKind::Eof]
        );
    }

    #[test]
    fn tracks_lines_and_skips_block_comments() {
        let tokens = lex("let a = 1;\n/* two\nlines */\nlet b = 2;").unwrap();
        let lets: Vec<usize> = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Let)
            .map(|t| t.line)
            .collect();
        assert_eq!(lets, vec![1, 4]);
    }

    #[test]
    fn lexes_hex_numbers() {
        assert_eq!(
            kinds("0x0 0xFF 0x10 0xdeadBEEF"),
            vec![
                TokenKind::Number(0.0),
                TokenKind::Number(255.0),
                TokenKind::Number(16.0),
                TokenKind::Number(0xdead_beef_u64 as f64),
                TokenKind::Eof,
            ]
        );
        assert!(lex("0x").is_err());
        assert!(lex("0xZZ").is_err());
    }

    #[test]
    fn lexes_compound_operators_dots_and_for_keywords() {
        assert_eq!(
            kinds(
                "x += 1; x -= 2; x *= 3; x /= 4; x %= 5; for i in 0..10 { p.x = 1; } for c in 0..=3 {}"
            ),
            vec![
                TokenKind::Identifier("x".into()),
                TokenKind::PlusEqual,
                TokenKind::Number(1.0),
                TokenKind::Semicolon,
                TokenKind::Identifier("x".into()),
                TokenKind::MinusEqual,
                TokenKind::Number(2.0),
                TokenKind::Semicolon,
                TokenKind::Identifier("x".into()),
                TokenKind::StarEqual,
                TokenKind::Number(3.0),
                TokenKind::Semicolon,
                TokenKind::Identifier("x".into()),
                TokenKind::SlashEqual,
                TokenKind::Number(4.0),
                TokenKind::Semicolon,
                TokenKind::Identifier("x".into()),
                TokenKind::PercentEqual,
                TokenKind::Number(5.0),
                TokenKind::Semicolon,
                TokenKind::For,
                TokenKind::Identifier("i".into()),
                TokenKind::In,
                TokenKind::Number(0.0),
                TokenKind::DotDot,
                TokenKind::Number(10.0),
                TokenKind::LeftBrace,
                TokenKind::Identifier("p".into()),
                TokenKind::Dot,
                TokenKind::Identifier("x".into()),
                TokenKind::Equal,
                TokenKind::Number(1.0),
                TokenKind::Semicolon,
                TokenKind::RightBrace,
                TokenKind::For,
                TokenKind::Identifier("c".into()),
                TokenKind::In,
                TokenKind::Number(0.0),
                TokenKind::DotDotEqual,
                TokenKind::Number(3.0),
                TokenKind::LeftBrace,
                TokenKind::RightBrace,
                TokenKind::Eof,
            ]
        );
        // A float literal still wins over a range dot.
        assert_eq!(
            kinds("1.5..2.5"),
            vec![
                TokenKind::Number(1.5),
                TokenKind::DotDot,
                TokenKind::Number(2.5),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn reports_errors() {
        assert_eq!(lex("let s = \"oops;").unwrap_err().line, 1);
        assert!(lex("let a = 1 & 2;").is_err());
        assert!(lex("/* never closed").is_err());
        assert!(lex("let x = 1; #").is_err());
    }
}
