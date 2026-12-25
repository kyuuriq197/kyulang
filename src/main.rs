use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use kyulang::run_source;
use kyulang::vm::VM;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
kyu — a tiny language with a bytecode VM

USAGE:
    kyu                Start the REPL
    kyu <file.kyu>     Run a script
    kyu -e <code>      Run code from the command line
    kyu --help         Show this help
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();

    match args.as_slice() {
        [] => {
            repl();
            ExitCode::SUCCESS
        }
        [flag] if flag == "--help" || flag == "-h" => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        [flag, code] if flag == "-e" => {
            let mut vm = VM::new();
            match run_source(&mut vm, code) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("error: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        [path] => {
            let source = match fs::read_to_string(path) {
                Ok(source) => source,
                Err(error) => {
                    eprintln!("error: cannot read '{path}': {error}");
                    return ExitCode::FAILURE;
                }
            };
            let mut vm = VM::new();
            match run_source(&mut vm, &source) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("error: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("error: unknown arguments\n");
            eprint!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn repl() {
    println!("kyu {VERSION} — REPL (type :help for commands, :quit to exit)");

    let mut vm = VM::new();
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    let mut buffer = String::new();

    loop {
        let prompt = if buffer.is_empty() { "kyu> " } else { "...> " };
        print!("{prompt}");
        let _ = io::stdout().flush();

        let line = match lines.next() {
            Some(Ok(line)) => line,
            _ => {
                println!();
                break;
            }
        };

        if buffer.is_empty() {
            match line.trim() {
                "" => continue,
                ":q" | ":quit" | ":exit" => break,
                ":help" => {
                    print_repl_help();
                    continue;
                }
                _ => {}
            }
        }

        buffer.push_str(&line);
        buffer.push('\n');

        if !is_complete(&buffer) {
            continue;
        }

        let source = std::mem::take(&mut buffer);
        if source.trim().is_empty() {
            continue;
        }

        if let Err(error) = run_source(&mut vm, &source) {
            eprintln!("error: {error}");
        }
    }
}

fn print_repl_help() {
    println!("Commands:");
    println!("  :help            show this help");
    println!("  :quit            exit the REPL");
    println!();
    println!("Quick reference:");
    println!("  let x = 10;                     declare a variable");
    println!("  x += 1;                         assign / compound assign");
    println!("  fn add(a, b) {{ return a + b; }}");
    println!("  if x > 5 {{ print(\"big\"); }} else {{ print(\"small\"); }}");
    println!("  while x > 0 {{ x -= 1; }}");
    println!("  for i in 0..5 {{ print(i); }}    loop over a range or array");
    println!("  let p = {{ x: 1, y: 2 }};           record (struct) value");
    println!("  p.x += 1;                       field access and update");
    println!("  print(\"hello\", 42);            builtin output");
    println!("  clock()                         seconds since the Unix epoch");
}

/// Rough check for the REPL: is the input ready to run, or does it wait for
/// more lines (unclosed braces / parentheses)?
fn is_complete(source: &str) -> bool {
    let mut depth: i32 = 0;
    let mut chars = source.chars().peekable();
    let mut in_string = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;

    while let Some(ch) = chars.next() {
        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
            }
            continue;
        }
        if in_block_comment {
            if ch == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_block_comment = false;
            }
            continue;
        }
        if in_string {
            if ch == '\\' {
                chars.next();
                continue;
            }
            if ch == '"' || ch == '\n' {
                in_string = false;
            }
            continue;
        }

        match ch {
            '"' => in_string = true,
            '/' if chars.peek() == Some(&'/') => {
                chars.next();
                in_line_comment = true;
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                in_block_comment = true;
            }
            '{' | '(' => depth += 1,
            '}' | ')' => depth -= 1,
            _ => {}
        }
    }

    depth <= 0
}

#[cfg(test)]
mod tests {
    use super::is_complete;

    #[test]
    fn detects_unclosed_input() {
        assert!(is_complete("let x = 1;"));
        assert!(!is_complete("fn f() {"));
        assert!(!is_complete("print((1 + 2)"));
        assert!(is_complete("fn f() { print(1); }"));
        assert!(is_complete("print(\"{\");"));
        assert!(is_complete("let x = 1; // {"));
        assert!(is_complete("let x = 1; /* { */"));
    }
}
