pub mod ast;
pub mod bytecode;
pub mod compiler;
pub mod error;
pub mod gfx;
pub mod lexer;
#[cfg(feature = "mobile")]
pub mod mobile;
pub mod parser;
pub mod token;
pub mod value;
pub mod vm;

#[cfg(not(any(feature = "desktop", feature = "mobile")))]
compile_error!("kyulang needs at least one backend feature: 'desktop' or 'mobile'");

use std::fmt;

use crate::compiler::compile;
use crate::error::Error;
use crate::lexer::lex;
use crate::parser::parse;
use crate::vm::{RuntimeError, VM};

#[derive(Debug)]
pub enum RunError {
    Compile(Error),
    Runtime(RuntimeError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::Compile(error) => write!(f, "{error}"),
            RunError::Runtime(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RunError {}

impl From<Error> for RunError {
    fn from(error: Error) -> Self {
        RunError::Compile(error)
    }
}

impl From<RuntimeError> for RunError {
    fn from(error: RuntimeError) -> Self {
        RunError::Runtime(error)
    }
}

/// Compile and run `source` on the given VM. Globals and functions persist
/// in the VM between calls.
pub fn run_source(vm: &mut VM, source: &str) -> Result<(), RunError> {
    let tokens = lex(source)?;
    let program = parse(&tokens)?;
    let compiled = compile(&program)?;
    vm.run(compiled)?;
    Ok(())
}
