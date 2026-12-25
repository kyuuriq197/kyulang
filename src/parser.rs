use crate::ast::{BinaryOp, Expr, FnDecl, Program, Stmt, UnaryOp};
use crate::error::Error;
use crate::token::{Token, TokenKind};

pub fn parse(tokens: &[Token]) -> Result<Program, Error> {
    Parser::new(tokens).parse_program()
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    loop_depth: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            loop_depth: 0,
        }
    }

    fn peek(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn line(&self) -> usize {
        self.tokens[self.pos].line
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        token
    }

    fn check(&self, kind: &TokenKind) -> bool {
        self.peek() == kind
    }

    fn matches(&mut self, kind: &TokenKind) -> bool {
        if self.check(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, what: &str) -> Result<Token, Error> {
        if self.check(kind) {
            Ok(self.advance())
        } else {
            Err(Error::new(
                self.line(),
                format!("Expected {what}, found {}", self.peek().describe()),
            ))
        }
    }

    fn expect_identifier(&mut self, what: &str) -> Result<(String, usize), Error> {
        let line = self.line();
        match self.peek().clone() {
            TokenKind::Identifier(name) => {
                self.advance();
                Ok((name, line))
            }
            other => Err(Error::new(
                line,
                format!("Expected {what}, found {}", other.describe()),
            )),
        }
    }

    fn parse_program(mut self) -> Result<Program, Error> {
        let mut program = Program::default();

        while !self.check(&TokenKind::Eof) {
            if self.check(&TokenKind::Fn) {
                program.functions.push(self.parse_fn_decl()?);
            } else {
                program.statements.push(self.parse_stmt()?);
            }
        }

        Ok(program)
    }

    fn parse_fn_decl(&mut self) -> Result<FnDecl, Error> {
        let line = self.line();
        self.advance(); // fn
        let (name, _) = self.expect_identifier("function name")?;
        self.expect(&TokenKind::LeftParen, "'(' after function name")?;

        let mut params = Vec::new();
        if !self.check(&TokenKind::RightParen) {
            loop {
                let (param, param_line) = self.expect_identifier("parameter name")?;
                if params.contains(&param) {
                    return Err(Error::new(
                        param_line,
                        format!("Duplicate parameter '{param}'"),
                    ));
                }
                params.push(param);
                if !self.matches(&TokenKind::Comma) {
                    break;
                }
            }
        }

        self.expect(&TokenKind::RightParen, "')' after parameters")?;
        let body = self.parse_block()?;

        Ok(FnDecl {
            name,
            params,
            body,
            line,
        })
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, Error> {
        let open_line = self.line();
        self.expect(&TokenKind::LeftBrace, "'{'")?;

        let mut stmts = Vec::new();
        while !self.check(&TokenKind::RightBrace) && !self.check(&TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
        }

        if self.check(&TokenKind::Eof) {
            return Err(Error::new(open_line, "Unclosed block: expected '}'"));
        }
        self.advance(); // }

        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Error> {
        let line = self.line();

        match self.peek() {
            TokenKind::Let => {
                self.advance();
                let (name, name_line) = self.expect_identifier("variable name")?;
                self.expect(&TokenKind::Equal, "'=' after variable name")?;
                let value = self.parse_expr()?;
                self.expect(&TokenKind::Semicolon, "';' after let statement")?;
                Ok(Stmt::Let {
                    name,
                    value,
                    line: name_line,
                })
            }
            TokenKind::If => self.parse_if(),
            TokenKind::While => {
                self.advance();
                let cond = self.parse_expr()?;
                self.loop_depth += 1;
                let body = self.parse_block();
                self.loop_depth -= 1;
                Ok(Stmt::While {
                    cond,
                    body: body?,
                    line,
                })
            }
            TokenKind::For => self.parse_for(),
            TokenKind::Break | TokenKind::Continue => {
                let is_break = matches!(self.peek(), TokenKind::Break);
                self.advance();
                self.expect(&TokenKind::Semicolon, "';' after break/continue")?;
                if self.loop_depth == 0 {
                    return Err(Error::new(
                        line,
                        if is_break {
                            "'break' outside of a loop"
                        } else {
                            "'continue' outside of a loop"
                        },
                    ));
                }
                Ok(if is_break {
                    Stmt::Break { line }
                } else {
                    Stmt::Continue { line }
                })
            }
            TokenKind::Return => {
                self.advance();
                let value = if self.check(&TokenKind::Semicolon) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&TokenKind::Semicolon, "';' after return")?;
                Ok(Stmt::Return { value, line })
            }
            TokenKind::LeftBrace => Ok(Stmt::Block(self.parse_block()?)),
            TokenKind::Fn => Err(Error::new(
                line,
                "Functions can only be declared at the top level",
            )),
            _ => self.parse_expr_or_assign(),
        }
    }

    fn parse_for(&mut self) -> Result<Stmt, Error> {
        let line = self.line();
        self.advance(); // for
        let (var, _) = self.expect_identifier("loop variable name")?;
        self.expect(&TokenKind::In, "'in' after loop variable")?;
        let first = self.parse_expr()?;
        let range = if self.check(&TokenKind::DotDot) || self.check(&TokenKind::DotDotEqual) {
            let inclusive = self.check(&TokenKind::DotDotEqual);
            self.advance();
            Some((self.parse_expr()?, inclusive))
        } else {
            None
        };

        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        let body = body?;

        match range {
            Some((end, inclusive)) => Ok(Stmt::ForRange {
                var,
                start: first,
                end,
                inclusive,
                body,
                line,
            }),
            None => Ok(Stmt::ForEach {
                var,
                iter: first,
                body,
                line,
            }),
        }
    }

    fn parse_expr_or_assign(&mut self) -> Result<Stmt, Error> {
        let expr = self.parse_expr()?;

        let compound = match self.peek() {
            TokenKind::PlusEqual => Some(BinaryOp::Add),
            TokenKind::MinusEqual => Some(BinaryOp::Sub),
            TokenKind::StarEqual => Some(BinaryOp::Mul),
            TokenKind::SlashEqual => Some(BinaryOp::Div),
            TokenKind::PercentEqual => Some(BinaryOp::Mod),
            _ => None,
        };
        if let Some(op) = compound {
            let eq_line = self.line();
            self.advance();
            let value = self.parse_expr()?;
            self.expect(&TokenKind::Semicolon, "';' after assignment")?;
            if !is_lvalue(&expr) {
                return Err(Error::new(eq_line, "Invalid assignment target"));
            }
            return Ok(Stmt::CompoundAssign {
                target: expr,
                op,
                value,
                line: eq_line,
            });
        }

        if self.check(&TokenKind::Equal) {
            let eq_line = self.line();
            self.advance(); // =
            let value = self.parse_expr()?;
            self.expect(&TokenKind::Semicolon, "';' after assignment")?;
            return match expr {
                Expr::Var { name, line } => Ok(Stmt::Assign { name, value, line }),
                Expr::Index {
                    target,
                    index,
                    line,
                } => Ok(Stmt::SetIndex {
                    target: *target,
                    index: *index,
                    value,
                    line,
                }),
                Expr::Field { target, name, line } => Ok(Stmt::SetField {
                    target: *target,
                    name,
                    value,
                    line,
                }),
                _ => Err(Error::new(eq_line, "Invalid assignment target")),
            };
        }

        self.expect(&TokenKind::Semicolon, "';' after expression")?;
        Ok(Stmt::Expr(expr))
    }

    fn parse_if(&mut self) -> Result<Stmt, Error> {
        let line = self.line();
        self.advance(); // if
        let cond = self.parse_expr()?;
        let then_branch = self.parse_block()?;

        let else_branch = if self.matches(&TokenKind::Else) {
            if self.check(&TokenKind::If) {
                vec![self.parse_if()?]
            } else {
                self.parse_block()?
            }
        } else {
            Vec::new()
        };

        Ok(Stmt::If {
            cond,
            then_branch,
            else_branch,
            line,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, Error> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, Error> {
        let mut left = self.parse_and()?;
        while self.check(&TokenKind::OrOr) {
            let line = self.line();
            self.advance();
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: BinaryOp::Or,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, Error> {
        let mut left = self.parse_equality()?;
        while self.check(&TokenKind::AndAnd) {
            let line = self.line();
            self.advance();
            let right = self.parse_equality()?;
            left = Expr::Binary {
                op: BinaryOp::And,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, Error> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = match self.peek() {
                TokenKind::EqualEqual => BinaryOp::Eq,
                TokenKind::BangEqual => BinaryOp::Ne,
                _ => break,
            };
            let line = self.line();
            self.advance();
            let right = self.parse_comparison()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, Error> {
        let mut left = self.parse_term()?;
        loop {
            let op = match self.peek() {
                TokenKind::Less => BinaryOp::Lt,
                TokenKind::LessEqual => BinaryOp::Le,
                TokenKind::Greater => BinaryOp::Gt,
                TokenKind::GreaterEqual => BinaryOp::Ge,
                _ => break,
            };
            let line = self.line();
            self.advance();
            let right = self.parse_term()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, Error> {
        let mut left = self.parse_factor()?;
        loop {
            let op = match self.peek() {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            let line = self.line();
            self.advance();
            let right = self.parse_factor()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, Error> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Mod,
                _ => break,
            };
            let line = self.line();
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                line,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, Error> {
        let op = match self.peek() {
            TokenKind::Bang => Some(UnaryOp::Not),
            TokenKind::Minus => Some(UnaryOp::Neg),
            _ => None,
        };

        if let Some(op) = op {
            let line = self.line();
            self.advance();
            let right = self.parse_unary()?;
            return Ok(Expr::Unary {
                op,
                right: Box::new(right),
                line,
            });
        }

        self.parse_postfix()
    }

    /// Function calls (`name(args)`) and indexing (`target[index]`).
    fn parse_postfix(&mut self) -> Result<Expr, Error> {
        let mut expr = self.parse_primary()?;

        loop {
            if self.check(&TokenKind::LeftParen) {
                let Expr::Var { name, line } = &expr else {
                    break;
                };
                let name = name.clone();
                let line = *line;
                self.advance(); // (
                let mut args = Vec::new();

                if !self.check(&TokenKind::RightParen) {
                    loop {
                        args.push(self.parse_expr()?);
                        if !self.matches(&TokenKind::Comma) {
                            break;
                        }
                    }
                }

                self.expect(&TokenKind::RightParen, "')' after arguments")?;
                expr = Expr::Call { name, args, line };
            } else if self.check(&TokenKind::LeftBracket) {
                let line = self.line();
                self.advance(); // [
                let index = self.parse_expr()?;
                self.expect(&TokenKind::RightBracket, "']' after index")?;
                expr = Expr::Index {
                    target: Box::new(expr),
                    index: Box::new(index),
                    line,
                };
            } else if self.check(&TokenKind::Dot) {
                let line = self.line();
                self.advance(); // .
                let (name, _) = self.expect_identifier("field name after '.'")?;
                expr = Expr::Field {
                    target: Box::new(expr),
                    name,
                    line,
                };
            } else {
                break;
            }
        }

        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, Error> {
        let line = self.line();
        match self.peek().clone() {
            TokenKind::Number(value) => {
                self.advance();
                Ok(Expr::Number(value))
            }
            TokenKind::Str(value) => {
                self.advance();
                Ok(Expr::Str(value))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::Bool(true))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::Bool(false))
            }
            TokenKind::Nil => {
                self.advance();
                Ok(Expr::Nil)
            }
            TokenKind::Identifier(name) => {
                self.advance();
                Ok(Expr::Var { name, line })
            }
            TokenKind::LeftParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(&TokenKind::RightParen, "')' after expression")?;
                Ok(expr)
            }
            TokenKind::LeftBracket => {
                self.advance();
                let mut items = Vec::new();

                if !self.check(&TokenKind::RightBracket) {
                    loop {
                        items.push(self.parse_expr()?);
                        if !self.matches(&TokenKind::Comma) {
                            break;
                        }
                        // Allow a trailing comma: [1, 2, 3,]
                        if self.check(&TokenKind::RightBracket) {
                            break;
                        }
                    }
                }

                self.expect(&TokenKind::RightBracket, "']' after array literal")?;
                Ok(Expr::Array { items, line })
            }
            TokenKind::LeftBrace => {
                self.advance();
                let mut fields: Vec<(String, Expr)> = Vec::new();

                if !self.check(&TokenKind::RightBrace) {
                    loop {
                        let (name, name_line) = self.expect_identifier("field name")?;
                        self.expect(&TokenKind::Colon, "':' after field name")?;
                        let value = self.parse_expr()?;
                        if fields.iter().any(|(existing, _)| existing == &name) {
                            return Err(Error::new(
                                name_line,
                                format!("Duplicate field '{name}' in record literal"),
                            ));
                        }
                        fields.push((name, value));
                        if !self.matches(&TokenKind::Comma) {
                            break;
                        }
                        // Allow a trailing comma: { x: 1, y: 2, }
                        if self.check(&TokenKind::RightBrace) {
                            break;
                        }
                    }
                }

                self.expect(&TokenKind::RightBrace, "'}' after record literal")?;
                Ok(Expr::Record { fields, line })
            }
            other => Err(Error::new(
                line,
                format!("Expected expression, found {}", other.describe()),
            )),
        }
    }
}

fn is_lvalue(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Var { .. } | Expr::Index { .. } | Expr::Field { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn program(source: &str) -> Program {
        let tokens = lex(source).unwrap();
        parse(&tokens).unwrap()
    }

    #[test]
    fn respects_operator_precedence() {
        let program = program("let x = 1 + 2 * 3 == 7 && !false || false;");
        let Stmt::Let { value, .. } = &program.statements[0] else {
            panic!("expected let");
        };
        let Expr::Binary {
            op: BinaryOp::Or, ..
        } = value
        else {
            panic!("expected || at the root");
        };
    }

    #[test]
    fn parses_functions_and_calls() {
        let program = program("fn add(a, b) { return a + b; } print(add(1, 2));");
        assert_eq!(program.functions.len(), 1);
        assert_eq!(program.functions[0].params, vec!["a", "b"]);
        assert_eq!(program.statements.len(), 1);
    }

    #[test]
    fn parses_assignment_and_else_if() {
        let program = program(
            "let x = 1; x = 2; if x == 1 { x = 3; } else if x == 2 { x = 4; } else { x = 5; }",
        );
        assert!(matches!(program.statements[1], Stmt::Assign { .. }));
        let Stmt::If { else_branch, .. } = &program.statements[2] else {
            panic!("expected if");
        };
        assert!(matches!(else_branch.as_slice(), [Stmt::If { .. }]));
    }

    #[test]
    fn parses_for_loops_compound_assignment_and_records() {
        let program = program(
            "let p = { x: 1, y: 2, }; p.x += 3; for i in 0..10 { p.x -= i; } for v in [1, 2] { p.y *= v; }",
        );
        assert_eq!(program.statements.len(), 4);
        let Stmt::Let {
            value: Expr::Record { fields, .. },
            ..
        } = &program.statements[0]
        else {
            panic!("expected record literal");
        };
        assert_eq!(fields.len(), 2);
        assert!(matches!(program.statements[1], Stmt::CompoundAssign { .. }));
        assert!(matches!(
            program.statements[2],
            Stmt::ForRange {
                inclusive: false,
                ..
            }
        ));
        assert!(matches!(program.statements[3], Stmt::ForEach { .. }));

        assert!(parse(&lex("let p = { x: 1, x: 2 };").unwrap()).is_err());
        assert!(parse(&lex("1 += 2;").unwrap()).is_err());
        assert!(parse(&lex("for x 0..3 {}").unwrap()).is_err());
    }

    #[test]
    fn reports_errors_with_lines() {
        let tokens = lex("let x = 1;\nlet y = ;").unwrap();
        let error = parse(&tokens).unwrap_err();
        assert_eq!(error.line, 2);

        let tokens = lex("fn f() { let x = 1; ").unwrap();
        assert!(parse(&tokens).is_err());
    }
}
