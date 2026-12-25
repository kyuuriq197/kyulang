use std::collections::HashSet;
use std::rc::Rc;

use crate::ast::{BinaryOp, Expr, FnDecl, Program, Stmt, UnaryOp};
use crate::bytecode::{BUILTIN_LEN, Chunk, Function, Op, builtin_id};
use crate::error::Error;
use crate::value::Value;

const MAX_LOCALS: usize = u8::MAX as usize + 1;
const MAX_CONSTANTS: usize = u16::MAX as usize;

/// Result of compiling a program: user functions (hoisted before execution)
/// plus the top-level `<script>` function.
pub struct Compiled {
    pub functions: Vec<Rc<Function>>,
    pub main: Rc<Function>,
}

pub fn compile(program: &Program) -> Result<Compiled, Error> {
    let mut seen = HashSet::new();
    let mut functions = Vec::with_capacity(program.functions.len());

    for decl in &program.functions {
        if builtin_id(&decl.name).is_some() {
            return Err(Error::new(
                decl.line,
                format!("Cannot redefine builtin '{}'", decl.name),
            ));
        }
        if !seen.insert(decl.name.clone()) {
            return Err(Error::new(
                decl.line,
                format!("Function '{}' is already defined", decl.name),
            ));
        }
        functions.push(Rc::new(compile_function(decl)?));
    }

    let main = Rc::new(compile_script(&program.statements)?);
    Ok(Compiled { functions, main })
}

struct Local {
    name: String,
    depth: usize,
}

struct LoopContext {
    /// Known jump target for `continue` (the condition check for `while`).
    /// `None` for `for` loops, whose step code is only emitted after the body;
    /// those `continue` jumps are collected in `continue_jumps` and patched.
    start: Option<usize>,
    /// Locals kept when leaving the loop with `break`.
    break_local_count: usize,
    /// Locals kept when jumping to the step/condition for `continue`.
    continue_local_count: usize,
    /// Jumps emitted by `break`, patched to the end of the loop.
    break_jumps: Vec<usize>,
    /// Jumps emitted by `continue` in `for` loops, patched to the step code.
    continue_jumps: Vec<usize>,
}

struct FnCompiler {
    chunk: Chunk,
    locals: Vec<Local>,
    scope_depth: usize,
    loops: Vec<LoopContext>,
}

impl FnCompiler {
    fn new(scope_depth: usize) -> Self {
        Self {
            chunk: Chunk::default(),
            locals: Vec::new(),
            scope_depth,
            loops: Vec::new(),
        }
    }

    fn emit(&mut self, op: Op, line: usize) -> usize {
        self.chunk.emit(op, line)
    }

    fn emit_jump(&mut self, op: Op, line: usize) -> usize {
        self.chunk.emit_jump(op, line)
    }

    fn patch_jump(&mut self, index: usize) {
        self.chunk.patch_jump(index);
    }

    fn add_const(&mut self, value: Value, line: usize) -> Result<u16, Error> {
        if let Some(index) = self
            .chunk
            .constants
            .iter()
            .position(|existing| existing.equals(&value))
        {
            return Ok(index as u16);
        }
        if self.chunk.constants.len() >= MAX_CONSTANTS {
            return Err(Error::new(line, "Too many constants in one function"));
        }
        let index = self.chunk.constants.len() as u16;
        self.chunk.constants.push(value);
        Ok(index)
    }

    fn add_name(&mut self, name: &str, line: usize) -> Result<u16, Error> {
        self.add_const(Value::str(name), line)
    }

    fn resolve_local(&self, name: &str) -> Option<u8> {
        self.locals
            .iter()
            .rposition(|local| local.name == name)
            .map(|slot| slot as u8)
    }

    /// Push the current value of a variable (local or global) onto the stack.
    fn load_var(&mut self, name: &str, line: usize) -> Result<(), Error> {
        if let Some(slot) = self.resolve_local(name) {
            self.emit(Op::GetLocal(slot), line);
        } else {
            let index = self.add_name(name, line)?;
            self.emit(Op::GetGlobal(index), line);
        }
        Ok(())
    }

    /// Pop the top of the stack into a variable (local or global).
    fn store_var(&mut self, name: &str, line: usize) -> Result<(), Error> {
        if let Some(slot) = self.resolve_local(name) {
            self.emit(Op::SetLocal(slot), line);
        } else {
            let index = self.add_name(name, line)?;
            self.emit(Op::SetGlobal(index), line);
        }
        Ok(())
    }

    /// Reserve a local slot. Hidden loop locals use names that cannot clash
    /// with user identifiers (they start with a space).
    fn add_local(&mut self, name: &str, depth: usize, line: usize) -> Result<u8, Error> {
        if self.locals.len() >= MAX_LOCALS {
            return Err(Error::new(line, "Too many local variables in function"));
        }
        let slot = self.locals.len() as u8;
        self.locals.push(Local {
            name: name.to_string(),
            depth,
        });
        Ok(slot)
    }
}

fn emit_binary(fc: &mut FnCompiler, op: BinaryOp, line: usize) {
    let op = match op {
        BinaryOp::Add => Op::Add,
        BinaryOp::Sub => Op::Sub,
        BinaryOp::Mul => Op::Mul,
        BinaryOp::Div => Op::Div,
        BinaryOp::Mod => Op::Mod,
        BinaryOp::Eq => Op::Eq,
        BinaryOp::Ne => Op::Ne,
        BinaryOp::Lt => Op::Lt,
        BinaryOp::Le => Op::Le,
        BinaryOp::Gt => Op::Gt,
        BinaryOp::Ge => Op::Ge,
        BinaryOp::And | BinaryOp::Or => unreachable!("logical operators are compiled separately"),
    };
    fc.emit(op, line);
}

fn compile_function(decl: &FnDecl) -> Result<Function, Error> {
    if decl.params.len() > u8::MAX as usize {
        return Err(Error::new(decl.line, "Too many parameters"));
    }

    let mut fc = FnCompiler::new(1);
    for param in &decl.params {
        fc.locals.push(Local {
            name: param.clone(),
            depth: 1,
        });
    }

    compile_block(&mut fc, &decl.body)?;
    fc.emit(Op::Nil, decl.line);
    fc.emit(Op::Return, decl.line);

    Ok(Function {
        name: decl.name.clone(),
        arity: decl.params.len() as u8,
        chunk: fc.chunk,
    })
}

fn compile_script(stmts: &[Stmt]) -> Result<Function, Error> {
    let mut fc = FnCompiler::new(0);
    for stmt in stmts {
        compile_stmt(&mut fc, stmt)?;
    }
    fc.emit(Op::Nil, 0);
    fc.emit(Op::Return, 0);

    Ok(Function {
        name: "<script>".to_string(),
        arity: 0,
        chunk: fc.chunk,
    })
}

fn compile_block(fc: &mut FnCompiler, stmts: &[Stmt]) -> Result<(), Error> {
    fc.scope_depth += 1;
    let base = fc.locals.len();

    for stmt in stmts {
        compile_stmt(fc, stmt)?;
    }

    let depth = fc.scope_depth;
    let end = fc.locals.len();
    while fc.locals.last().is_some_and(|local| local.depth == depth) {
        fc.locals.pop();
    }
    let dropped = end - base;
    if dropped > 0 {
        fc.emit(Op::PopLocals(dropped as u8), 0);
    }
    fc.scope_depth -= 1;

    Ok(())
}

fn compile_stmt(fc: &mut FnCompiler, stmt: &Stmt) -> Result<(), Error> {
    match stmt {
        Stmt::Let { name, value, line } => {
            compile_expr(fc, value)?;

            if fc.scope_depth == 0 {
                let index = fc.add_name(name, *line)?;
                fc.emit(Op::DefineGlobal(index), *line);
            } else {
                let depth = fc.scope_depth;
                let redeclared = fc
                    .locals
                    .iter()
                    .rev()
                    .take_while(|local| local.depth == depth)
                    .any(|local| local.name == *name);
                if redeclared {
                    return Err(Error::new(
                        *line,
                        format!("Variable '{name}' is already declared in this scope"),
                    ));
                }
                if fc.locals.len() >= MAX_LOCALS {
                    return Err(Error::new(*line, "Too many local variables in function"));
                }
                let slot = fc.locals.len();
                fc.locals.push(Local {
                    name: name.clone(),
                    depth,
                });
                fc.emit(Op::DefineLocal(slot as u8), *line);
            }
        }
        Stmt::Assign { name, value, line } => {
            compile_expr(fc, value)?;
            fc.store_var(name, *line)?;
        }
        Stmt::SetIndex {
            target,
            index,
            value,
            line,
        } => {
            compile_expr(fc, target)?;
            compile_expr(fc, index)?;
            compile_expr(fc, value)?;
            fc.emit(Op::SetIndex, *line);
        }
        Stmt::SetField {
            target,
            name,
            value,
            line,
        } => {
            compile_expr(fc, target)?;
            compile_expr(fc, value)?;
            let index = fc.add_name(name, *line)?;
            fc.emit(Op::SetField(index), *line);
        }
        Stmt::CompoundAssign {
            target,
            op,
            value,
            line,
        } => match target {
            Expr::Var {
                name,
                line: var_line,
            } => {
                fc.load_var(name, *var_line)?;
                compile_expr(fc, value)?;
                emit_binary(fc, *op, *line);
                fc.store_var(name, *var_line)?;
            }
            Expr::Index {
                target,
                index,
                line: target_line,
            } => {
                // Evaluate the container and index once, then read, combine
                // and store back: [target, index] -> ... -> SetIndex.
                compile_expr(fc, target)?;
                compile_expr(fc, index)?;
                fc.emit(Op::Dup2, *target_line);
                fc.emit(Op::GetIndex, *target_line);
                compile_expr(fc, value)?;
                emit_binary(fc, *op, *line);
                fc.emit(Op::SetIndex, *target_line);
            }
            Expr::Field {
                target,
                name,
                line: target_line,
            } => {
                let index = fc.add_name(name, *target_line)?;
                compile_expr(fc, target)?;
                fc.emit(Op::Dup, *target_line);
                fc.emit(Op::GetField(index), *target_line);
                compile_expr(fc, value)?;
                emit_binary(fc, *op, *line);
                fc.emit(Op::SetField(index), *target_line);
            }
            _ => return Err(Error::new(*line, "Invalid assignment target")),
        },
        Stmt::Break { line } => {
            let drop = match fc.loops.last() {
                Some(context) => fc.locals.len() - context.break_local_count,
                None => return Err(Error::new(*line, "'break' outside of a loop")),
            };
            if drop > 0 {
                fc.emit(Op::PopLocals(drop as u8), *line);
            }
            let jump = fc.emit_jump(Op::Jump(0), *line);
            if let Some(context) = fc.loops.last_mut() {
                context.break_jumps.push(jump);
            }
        }
        Stmt::Continue { line } => {
            let (drop, start) = match fc.loops.last() {
                Some(context) => (
                    fc.locals.len() - context.continue_local_count,
                    context.start,
                ),
                None => return Err(Error::new(*line, "'continue' outside of a loop")),
            };
            if drop > 0 {
                fc.emit(Op::PopLocals(drop as u8), *line);
            }
            match start {
                Some(start) => {
                    fc.emit(Op::Jump(start), *line);
                }
                None => {
                    let jump = fc.emit_jump(Op::Jump(0), *line);
                    if let Some(context) = fc.loops.last_mut() {
                        context.continue_jumps.push(jump);
                    }
                }
            }
        }
        Stmt::If {
            cond,
            then_branch,
            else_branch,
            line,
        } => {
            compile_expr(fc, cond)?;
            let else_jump = fc.emit_jump(Op::JumpIfFalse(0), *line);

            compile_block(fc, then_branch)?;

            if else_branch.is_empty() {
                fc.patch_jump(else_jump);
            } else {
                let end_jump = fc.emit_jump(Op::Jump(0), *line);
                fc.patch_jump(else_jump);
                compile_block(fc, else_branch)?;
                fc.patch_jump(end_jump);
            }
        }
        Stmt::While { cond, body, line } => {
            let loop_start = fc.chunk.code.len();
            compile_expr(fc, cond)?;
            let exit_jump = fc.emit_jump(Op::JumpIfFalse(0), *line);
            let local_count = fc.locals.len();
            fc.loops.push(LoopContext {
                start: Some(loop_start),
                break_local_count: local_count,
                continue_local_count: local_count,
                break_jumps: Vec::new(),
                continue_jumps: Vec::new(),
            });
            compile_block(fc, body)?;
            fc.emit(Op::Jump(loop_start), *line);
            let context = fc.loops.pop().expect("loop context");
            for jump in context.break_jumps {
                fc.patch_jump(jump);
            }
            fc.patch_jump(exit_jump);
        }
        Stmt::ForRange {
            var,
            start,
            end,
            inclusive,
            body,
            line,
        } => {
            // for var in start..end: hidden counter + limit locals live in the
            // loop's own scope; `var` is refreshed from the counter each pass.
            fc.scope_depth += 1;
            let depth = fc.scope_depth;
            let break_count = fc.locals.len();

            let counter = fc.add_local(" for.counter", depth, *line)?;
            compile_expr(fc, start)?;
            fc.emit(Op::DefineLocal(counter), *line);
            let limit = fc.add_local(" for.limit", depth, *line)?;
            compile_expr(fc, end)?;
            fc.emit(Op::DefineLocal(limit), *line);
            let var_slot = fc.add_local(var, depth, *line)?;
            fc.emit(Op::Nil, *line);
            fc.emit(Op::DefineLocal(var_slot), *line);

            let check_start = fc.chunk.code.len();
            fc.emit(Op::GetLocal(counter), *line);
            fc.emit(Op::GetLocal(limit), *line);
            fc.emit(Op::RangeCheck(*inclusive), *line);
            let exit_jump = fc.emit_jump(Op::JumpIfFalse(0), *line);
            fc.emit(Op::GetLocal(counter), *line);
            fc.emit(Op::SetLocal(var_slot), *line);

            let continue_count = fc.locals.len();
            fc.loops.push(LoopContext {
                start: None,
                break_local_count: break_count,
                continue_local_count: continue_count,
                break_jumps: Vec::new(),
                continue_jumps: Vec::new(),
            });
            compile_block(fc, body)?;

            // The step code starts here; point every `continue` in the body at it.
            let context = fc.loops.pop().expect("loop context");
            for jump in context.continue_jumps {
                fc.patch_jump(jump);
            }
            fc.emit(Op::GetLocal(counter), *line);
            let one = fc.add_const(Value::Number(1.0), *line)?;
            fc.emit(Op::Const(one), *line);
            fc.emit(Op::Add, *line);
            fc.emit(Op::SetLocal(counter), *line);
            fc.emit(Op::Jump(check_start), *line);

            // Normal exit falls through the loop check and drops the three
            // loop locals; `break` already popped them and jumps past this.
            fc.patch_jump(exit_jump);
            let loop_locals = fc.locals.len() - break_count;
            if loop_locals > 0 {
                fc.emit(Op::PopLocals(loop_locals as u8), *line);
            }
            for jump in context.break_jumps {
                fc.patch_jump(jump);
            }

            fc.locals.truncate(break_count);
            fc.scope_depth -= 1;
        }
        Stmt::ForEach {
            var,
            iter,
            body,
            line,
        } => {
            // for var in iterable: hidden locals hold the iterable and the
            // current index; works for arrays and strings via len + index.
            fc.scope_depth += 1;
            let depth = fc.scope_depth;
            let break_count = fc.locals.len();

            let iter_slot = fc.add_local(" for.iter", depth, *line)?;
            compile_expr(fc, iter)?;
            fc.emit(Op::DefineLocal(iter_slot), *line);
            let index_slot = fc.add_local(" for.index", depth, *line)?;
            let zero = fc.add_const(Value::Number(0.0), *line)?;
            fc.emit(Op::Const(zero), *line);
            fc.emit(Op::DefineLocal(index_slot), *line);
            let var_slot = fc.add_local(var, depth, *line)?;
            fc.emit(Op::Nil, *line);
            fc.emit(Op::DefineLocal(var_slot), *line);

            let check_start = fc.chunk.code.len();
            fc.emit(Op::GetLocal(index_slot), *line);
            fc.emit(Op::GetLocal(iter_slot), *line);
            fc.emit(Op::CallBuiltin(BUILTIN_LEN, 1), *line);
            fc.emit(Op::Lt, *line);
            let exit_jump = fc.emit_jump(Op::JumpIfFalse(0), *line);
            fc.emit(Op::GetLocal(iter_slot), *line);
            fc.emit(Op::GetLocal(index_slot), *line);
            fc.emit(Op::GetIndex, *line);
            fc.emit(Op::SetLocal(var_slot), *line);

            let continue_count = fc.locals.len();
            fc.loops.push(LoopContext {
                start: None,
                break_local_count: break_count,
                continue_local_count: continue_count,
                break_jumps: Vec::new(),
                continue_jumps: Vec::new(),
            });
            compile_block(fc, body)?;

            // The step code starts here; point every `continue` in the body at it.
            let context = fc.loops.pop().expect("loop context");
            for jump in context.continue_jumps {
                fc.patch_jump(jump);
            }
            fc.emit(Op::GetLocal(index_slot), *line);
            let one = fc.add_const(Value::Number(1.0), *line)?;
            fc.emit(Op::Const(one), *line);
            fc.emit(Op::Add, *line);
            fc.emit(Op::SetLocal(index_slot), *line);
            fc.emit(Op::Jump(check_start), *line);

            fc.patch_jump(exit_jump);
            let loop_locals = fc.locals.len() - break_count;
            if loop_locals > 0 {
                fc.emit(Op::PopLocals(loop_locals as u8), *line);
            }
            for jump in context.break_jumps {
                fc.patch_jump(jump);
            }

            fc.locals.truncate(break_count);
            fc.scope_depth -= 1;
        }
        Stmt::Return { value, line } => {
            match value {
                Some(expr) => compile_expr(fc, expr)?,
                None => {
                    fc.emit(Op::Nil, *line);
                }
            }
            fc.emit(Op::Return, *line);
        }
        Stmt::Expr(expr) => {
            compile_expr(fc, expr)?;
            fc.emit(Op::Pop, 0);
        }
        Stmt::Block(stmts) => compile_block(fc, stmts)?,
    }

    Ok(())
}

fn compile_expr(fc: &mut FnCompiler, expr: &Expr) -> Result<(), Error> {
    match expr {
        Expr::Number(value) => {
            let index = fc.add_const(Value::Number(*value), 0)?;
            fc.emit(Op::Const(index), 0);
        }
        Expr::Str(text) => {
            let index = fc.add_const(Value::str(text.clone()), 0)?;
            fc.emit(Op::Const(index), 0);
        }
        Expr::Bool(true) => {
            fc.emit(Op::True, 0);
        }
        Expr::Bool(false) => {
            fc.emit(Op::False, 0);
        }
        Expr::Nil => {
            fc.emit(Op::Nil, 0);
        }
        Expr::Var { name, line } => {
            fc.load_var(name, *line)?;
        }
        Expr::Unary { op, right, line } => {
            compile_expr(fc, right)?;
            let op = match op {
                UnaryOp::Neg => Op::Neg,
                UnaryOp::Not => Op::Not,
            };
            fc.emit(op, *line);
        }
        Expr::Binary {
            op,
            left,
            right,
            line,
        } => match op {
            BinaryOp::And => {
                compile_expr(fc, left)?;
                fc.emit(Op::Dup, *line);
                let end_jump = fc.emit_jump(Op::JumpIfFalse(0), *line);
                fc.emit(Op::Pop, *line);
                compile_expr(fc, right)?;
                fc.patch_jump(end_jump);
            }
            BinaryOp::Or => {
                compile_expr(fc, left)?;
                fc.emit(Op::Dup, *line);
                let end_jump = fc.emit_jump(Op::JumpIfTrue(0), *line);
                fc.emit(Op::Pop, *line);
                compile_expr(fc, right)?;
                fc.patch_jump(end_jump);
            }
            _ => {
                compile_expr(fc, left)?;
                compile_expr(fc, right)?;
                emit_binary(fc, *op, *line);
            }
        },
        Expr::Call { name, args, line } => {
            if args.len() > u8::MAX as usize {
                return Err(Error::new(*line, "Too many arguments in call"));
            }
            for arg in args {
                compile_expr(fc, arg)?;
            }
            let argc = args.len() as u8;
            if let Some(id) = builtin_id(name) {
                fc.emit(Op::CallBuiltin(id, argc), *line);
            } else {
                let index = fc.add_name(name, *line)?;
                fc.emit(Op::Call(index, argc), *line);
            }
        }
        Expr::Array { items, line } => {
            if items.len() > u16::MAX as usize {
                return Err(Error::new(*line, "Too many elements in array literal"));
            }
            for item in items {
                compile_expr(fc, item)?;
            }
            fc.emit(Op::MakeArray(items.len() as u16), *line);
        }
        Expr::Index {
            target,
            index,
            line,
        } => {
            compile_expr(fc, target)?;
            compile_expr(fc, index)?;
            fc.emit(Op::GetIndex, *line);
        }
        Expr::Field { target, name, line } => {
            let index = fc.add_name(name, *line)?;
            compile_expr(fc, target)?;
            fc.emit(Op::GetField(index), *line);
        }
        Expr::Record { fields, line } => {
            if fields.len() > u16::MAX as usize {
                return Err(Error::new(*line, "Too many fields in record literal"));
            }
            for (name, value) in fields {
                let key = fc.add_name(name, *line)?;
                fc.emit(Op::Const(key), *line);
                compile_expr(fc, value)?;
            }
            fc.emit(Op::MakeRecord(fields.len() as u16), *line);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;
    use crate::parser::parse;

    fn compile_source(source: &str) -> Result<Compiled, Error> {
        let tokens = lex(source)?;
        let program = parse(&tokens)?;
        compile(&program)
    }

    #[test]
    fn rejects_duplicates_and_builtin_redefinition() {
        assert!(compile_source("fn f() {} fn f() {}").is_err());
        assert!(compile_source("fn print() {}").is_err());
    }

    #[test]
    fn rejects_redeclaration_in_same_scope() {
        assert!(compile_source("fn f() { let a = 1; let a = 2; }").is_err());
        // Shadowing in a nested block is fine.
        assert!(compile_source("fn f() { let a = 1; { let a = 2; } return a; }").is_ok());
    }

    #[test]
    fn compiles_control_flow_with_valid_jumps() {
        let compiled = compile_source(
            "fn f(n) { let s = 0; while n > 0 { if n % 2 == 0 { s = s + n; } else { s = s - 1; } n = n - 1; } return s; }",
        )
        .unwrap();
        let chunk = &compiled.functions[0].chunk;
        for op in &chunk.code {
            match op {
                Op::Jump(target) | Op::JumpIfFalse(target) | Op::JumpIfTrue(target) => {
                    assert!(*target <= chunk.code.len());
                }
                Op::Const(index)
                | Op::GetGlobal(index)
                | Op::DefineGlobal(index)
                | Op::SetGlobal(index) => {
                    assert!((*index as usize) < chunk.constants.len());
                }
                _ => {}
            }
        }
    }

    #[test]
    fn compiles_for_loops_records_and_compound_assignment() {
        let compiled = compile_source(
            "fn f() { let s = 0; for i in 0..4 { if i == 2 { continue; } s += i; } let p = { x: 1 }; p.x += s; for v in [1, 2] { p.x -= v; } return p.x; }",
        )
        .unwrap();
        let chunk = &compiled.functions[0].chunk;
        let mut jumps = 0;
        for op in &chunk.code {
            match op {
                Op::Jump(target) | Op::JumpIfFalse(target) | Op::JumpIfTrue(target) => {
                    jumps += 1;
                    assert!(*target <= chunk.code.len());
                }
                Op::Const(index)
                | Op::GetGlobal(index)
                | Op::DefineGlobal(index)
                | Op::SetGlobal(index)
                | Op::GetField(index)
                | Op::SetField(index) => {
                    assert!((*index as usize) < chunk.constants.len());
                }
                _ => {}
            }
        }
        assert!(jumps > 0);
        assert!(chunk.code.iter().any(|op| matches!(op, Op::MakeRecord(1))));
        assert!(
            chunk
                .code
                .iter()
                .any(|op| matches!(op, Op::RangeCheck(false)))
        );
        assert!(compile_source("fn f() { break; }").is_err());
        assert!(compile_source("fn f() { for i in 0..2 { continue; } }").is_ok());
    }
}
