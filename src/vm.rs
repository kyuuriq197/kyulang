use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bytecode::{
    BUILTIN_ABS, BUILTIN_ATAN2, BUILTIN_CLEAR, BUILTIN_CLOCK, BUILTIN_COS, BUILTIN_FLOOR,
    BUILTIN_HLINE, BUILTIN_KEY_DOWN, BUILTIN_KEY_PRESSED, BUILTIN_LEN, BUILTIN_LINE, BUILTIN_MAX,
    BUILTIN_MIN, BUILTIN_PIXEL, BUILTIN_PIXEL_AT, BUILTIN_POP, BUILTIN_PRESENT, BUILTIN_PRINT,
    BUILTIN_PUSH, BUILTIN_RECT, BUILTIN_SAVE_PPM, BUILTIN_SET_FPS, BUILTIN_SET_TITLE, BUILTIN_SIN,
    BUILTIN_SQRT, BUILTIN_STR, BUILTIN_TEXT, BUILTIN_VLINE, BUILTIN_VTEX, BUILTIN_WINDOW, Function,
    Op,
};
use crate::compiler::Compiled;
use crate::gfx::{KEY_NAMES, Platform, key_code_valid};
use crate::value::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    pub function: String,
    pub line: usize,
    pub message: String,
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "runtime error in '{}' (line {}): {}",
            self.function, self.line, self.message
        )
    }
}

impl std::error::Error for RuntimeError {}

struct Frame {
    func: Rc<Function>,
    ip: usize,
    locals: Vec<Value>,
}

/// Bytecode virtual machine. Keeps globals and functions between `run` calls,
/// which is what the REPL uses.
#[derive(Default)]
pub struct VM {
    stack: Vec<Value>,
    frames: Vec<Frame>,
    globals: HashMap<String, Value>,
    functions: HashMap<String, Rc<Function>>,
    platform: Platform,
}

impl VM {
    pub fn new() -> Self {
        let mut vm = Self::default();
        // Expose key bindings as globals: KEY_W, KEY_UP, ...
        for (index, name) in KEY_NAMES.iter().enumerate() {
            vm.globals
                .insert((*name).to_string(), Value::Number((index + 1) as f64));
        }
        vm
    }

    /// Route windowed output and keyboard input to a mobile host surface.
    #[cfg(feature = "mobile")]
    pub fn attach_mobile(&mut self, state: std::sync::Arc<crate::mobile::MobileState>) {
        self.platform.attach_mobile(state);
    }

    pub fn run(&mut self, program: Compiled) -> Result<(), RuntimeError> {
        for func in program.functions {
            self.functions.insert(func.name.clone(), func);
        }

        self.stack.clear();
        self.frames.clear();
        self.frames.push(Frame {
            func: program.main,
            ip: 0,
            locals: Vec::new(),
        });

        let result = self.execute();
        self.stack.clear();
        self.frames.clear();
        result
    }

    fn error(&self, func: &Function, ip: usize, message: impl Into<String>) -> RuntimeError {
        // `ip` is the index of the instruction that failed.
        let line = func.chunk.lines.get(ip).copied().unwrap_or(0);
        RuntimeError {
            function: func.name.clone(),
            line,
            message: message.into(),
        }
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().unwrap_or(Value::Nil)
    }

    fn constant_str(func: &Function, index: u16) -> &str {
        match func.chunk.constants.get(index as usize) {
            Some(Value::Str(text)) => text,
            _ => "<invalid constant>",
        }
    }

    fn binary_numbers(
        &mut self,
        func: &Function,
        ip: usize,
        op: &str,
    ) -> Result<(f64, f64), RuntimeError> {
        let b = self.pop();
        let a = self.pop();
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => Ok((a, b)),
            (a, b) => Err(self.error(
                func,
                ip,
                format!(
                    "Operator '{op}' expects numbers, got {} and {}",
                    a.type_name(),
                    b.type_name()
                ),
            )),
        }
    }

    fn compare(
        &mut self,
        func: &Function,
        ip: usize,
        op: &str,
        check: fn(&Value, &Value) -> Option<bool>,
    ) -> Result<(), RuntimeError> {
        let b = self.pop();
        let a = self.pop();
        match check(&a, &b) {
            Some(result) => {
                self.stack.push(Value::Bool(result));
                Ok(())
            }
            None => Err(self.error(
                func,
                ip,
                format!(
                    "Operator '{op}' expects two numbers or two strings, got {} and {}",
                    a.type_name(),
                    b.type_name()
                ),
            )),
        }
    }

    fn require_arity(name: &str, args: &[Value], expected: &[usize]) -> Result<(), String> {
        if expected.contains(&args.len()) {
            return Ok(());
        }
        let counts = expected
            .iter()
            .map(|count| count.to_string())
            .collect::<Vec<_>>()
            .join(" or ");
        Err(format!(
            "{name}() expects {counts} argument(s), got {}",
            args.len()
        ))
    }

    fn number_arg(name: &str, args: &[Value], index: usize) -> Result<f64, String> {
        match &args[index] {
            Value::Number(value) => Ok(*value),
            other => Err(format!(
                "{name}(): argument {} must be a number, got {}",
                index + 1,
                other.type_name()
            )),
        }
    }

    fn int_arg(name: &str, args: &[Value], index: usize) -> Result<i64, String> {
        Ok(Self::number_arg(name, args, index)? as i64)
    }

    fn color_arg(name: &str, args: &[Value], index: usize) -> Result<u32, String> {
        Ok((Self::number_arg(name, args, index)? as u32) & 0xFF_FFFF)
    }

    fn str_arg<'a>(name: &str, args: &'a [Value], index: usize) -> Result<&'a str, String> {
        match &args[index] {
            Value::Str(text) => Ok(text),
            other => Err(format!(
                "{name}(): argument {} must be a string, got {}",
                index + 1,
                other.type_name()
            )),
        }
    }

    fn call_builtin(&mut self, id: u8, args: &[Value]) -> Result<Value, String> {
        match id {
            BUILTIN_PRINT => {
                let line = args
                    .iter()
                    .map(|value| value.to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                println!("{line}");
                Ok(Value::Nil)
            }
            BUILTIN_CLOCK => {
                if !args.is_empty() {
                    return Err("clock() takes no arguments".to_string());
                }
                let seconds = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|duration| duration.as_secs_f64())
                    .unwrap_or(0.0);
                Ok(Value::Number(seconds))
            }
            BUILTIN_WINDOW => {
                Self::require_arity("window", args, &[3, 4])?;
                let title = Self::str_arg("window", args, 0)?;
                let width = Self::int_arg("window", args, 1)?;
                let height = Self::int_arg("window", args, 2)?;
                let scale = if args.len() == 4 {
                    Self::int_arg("window", args, 3)?
                } else {
                    1
                };
                if width < 1 || height < 1 {
                    return Err("window(): width and height must be positive".to_string());
                }
                let scale = usize::try_from(scale)
                    .map_err(|_| "window(): scale must be 0 (headless) or positive".to_string())?;
                self.platform
                    .open(title, width as usize, height as usize, scale)?;
                Ok(Value::Nil)
            }
            BUILTIN_PRESENT => {
                Self::require_arity("present", args, &[0])?;
                Ok(Value::Bool(self.platform.present()?))
            }
            BUILTIN_CLEAR => {
                Self::require_arity("clear", args, &[1])?;
                self.platform.clear(Self::color_arg("clear", args, 0)?)?;
                Ok(Value::Nil)
            }
            BUILTIN_PIXEL => {
                Self::require_arity("pixel", args, &[3])?;
                self.platform.pixel(
                    Self::int_arg("pixel", args, 0)?,
                    Self::int_arg("pixel", args, 1)?,
                    Self::color_arg("pixel", args, 2)?,
                )?;
                Ok(Value::Nil)
            }
            BUILTIN_PIXEL_AT => {
                Self::require_arity("pixel_at", args, &[2])?;
                let color = self.platform.pixel_at(
                    Self::int_arg("pixel_at", args, 0)?,
                    Self::int_arg("pixel_at", args, 1)?,
                )?;
                Ok(Value::Number(color as f64))
            }
            BUILTIN_RECT => {
                Self::require_arity("rect", args, &[5])?;
                self.platform.rect(
                    Self::int_arg("rect", args, 0)?,
                    Self::int_arg("rect", args, 1)?,
                    Self::int_arg("rect", args, 2)?,
                    Self::int_arg("rect", args, 3)?,
                    Self::color_arg("rect", args, 4)?,
                )?;
                Ok(Value::Nil)
            }
            BUILTIN_HLINE => {
                Self::require_arity("hline", args, &[4])?;
                self.platform.hline(
                    Self::int_arg("hline", args, 0)?,
                    Self::int_arg("hline", args, 1)?,
                    Self::int_arg("hline", args, 2)?,
                    Self::color_arg("hline", args, 3)?,
                )?;
                Ok(Value::Nil)
            }
            BUILTIN_VLINE => {
                Self::require_arity("vline", args, &[4])?;
                self.platform.vline(
                    Self::int_arg("vline", args, 0)?,
                    Self::int_arg("vline", args, 1)?,
                    Self::int_arg("vline", args, 2)?,
                    Self::color_arg("vline", args, 3)?,
                )?;
                Ok(Value::Nil)
            }
            BUILTIN_LINE => {
                Self::require_arity("line", args, &[5])?;
                self.platform.line(
                    Self::int_arg("line", args, 0)?,
                    Self::int_arg("line", args, 1)?,
                    Self::int_arg("line", args, 2)?,
                    Self::int_arg("line", args, 3)?,
                    Self::color_arg("line", args, 4)?,
                )?;
                Ok(Value::Nil)
            }
            BUILTIN_KEY_DOWN => {
                Self::require_arity("key_down", args, &[1])?;
                let code = Self::int_arg("key_down", args, 0)?;
                if !key_code_valid(code) {
                    return Err(format!("key_down(): unknown key code {code}"));
                }
                Ok(Value::Bool(self.platform.key_down(code)))
            }
            BUILTIN_KEY_PRESSED => {
                Self::require_arity("key_pressed", args, &[1])?;
                let code = Self::int_arg("key_pressed", args, 0)?;
                if !key_code_valid(code) {
                    return Err(format!("key_pressed(): unknown key code {code}"));
                }
                Ok(Value::Bool(self.platform.key_pressed(code)))
            }
            BUILTIN_SET_FPS => {
                Self::require_arity("set_fps", args, &[1])?;
                let fps = Self::int_arg("set_fps", args, 0)?;
                if !(0..=1000).contains(&fps) {
                    return Err(
                        "set_fps(): fps must be between 0 and 1000 (0 = unlimited)".to_string()
                    );
                }
                self.platform.set_fps(fps as usize);
                Ok(Value::Nil)
            }
            BUILTIN_SET_TITLE => {
                Self::require_arity("set_title", args, &[1])?;
                self.platform
                    .set_title(Self::str_arg("set_title", args, 0)?);
                Ok(Value::Nil)
            }
            BUILTIN_SQRT => {
                Self::require_arity("sqrt", args, &[1])?;
                let x = Self::number_arg("sqrt", args, 0)?;
                if x < 0.0 {
                    return Err("sqrt(): argument must not be negative".to_string());
                }
                Ok(Value::Number(x.sqrt()))
            }
            BUILTIN_SIN => {
                Self::require_arity("sin", args, &[1])?;
                Ok(Value::Number(Self::number_arg("sin", args, 0)?.sin()))
            }
            BUILTIN_COS => {
                Self::require_arity("cos", args, &[1])?;
                Ok(Value::Number(Self::number_arg("cos", args, 0)?.cos()))
            }
            BUILTIN_FLOOR => {
                Self::require_arity("floor", args, &[1])?;
                Ok(Value::Number(Self::number_arg("floor", args, 0)?.floor()))
            }
            BUILTIN_ABS => {
                Self::require_arity("abs", args, &[1])?;
                Ok(Value::Number(Self::number_arg("abs", args, 0)?.abs()))
            }
            BUILTIN_MIN => {
                Self::require_arity("min", args, &[2])?;
                let a = Self::number_arg("min", args, 0)?;
                let b = Self::number_arg("min", args, 1)?;
                Ok(Value::Number(a.min(b)))
            }
            BUILTIN_MAX => {
                Self::require_arity("max", args, &[2])?;
                let a = Self::number_arg("max", args, 0)?;
                let b = Self::number_arg("max", args, 1)?;
                Ok(Value::Number(a.max(b)))
            }
            BUILTIN_LEN => {
                Self::require_arity("len", args, &[1])?;
                let length = match &args[0] {
                    Value::Str(text) => text.chars().count(),
                    Value::Array(items) => items.borrow().len(),
                    other => {
                        return Err(format!(
                            "len(): argument must be an array or string, got {}",
                            other.type_name()
                        ));
                    }
                };
                Ok(Value::Number(length as f64))
            }
            BUILTIN_PUSH => {
                Self::require_arity("push", args, &[2])?;
                let Value::Array(items) = &args[0] else {
                    return Err(format!(
                        "push(): argument 1 must be an array, got {}",
                        args[0].type_name()
                    ));
                };
                let mut items = items.borrow_mut();
                items.push(args[1].clone());
                Ok(Value::Number(items.len() as f64))
            }
            BUILTIN_POP => {
                Self::require_arity("pop", args, &[1])?;
                let Value::Array(items) = &args[0] else {
                    return Err(format!(
                        "pop(): argument 1 must be an array, got {}",
                        args[0].type_name()
                    ));
                };
                let value = items.borrow_mut().pop();
                Ok(value.unwrap_or(Value::Nil))
            }
            BUILTIN_TEXT => {
                Self::require_arity("text", args, &[4, 5])?;
                let x = Self::int_arg("text", args, 0)?;
                let y = Self::int_arg("text", args, 1)?;
                let content = Self::str_arg("text", args, 2)?;
                let color = Self::color_arg("text", args, 3)?;
                let scale = if args.len() == 5 {
                    let scale = Self::int_arg("text", args, 4)?;
                    usize::try_from(scale)
                        .map_err(|_| "text(): scale must be between 1 and 8".to_string())?
                } else {
                    1
                };
                self.platform.text(x, y, content, color, scale)?;
                Ok(Value::Nil)
            }
            BUILTIN_VTEX => {
                Self::require_arity("vtex", args, &[9])?;
                let x = Self::int_arg("vtex", args, 0)?;
                let y0 = Self::int_arg("vtex", args, 1)?;
                let y1 = Self::int_arg("vtex", args, 2)?;
                let Value::Array(texture) = &args[3] else {
                    return Err(format!(
                        "vtex(): argument 4 must be an array, got {}",
                        args[3].type_name()
                    ));
                };
                let base = Self::int_arg("vtex", args, 4)?;
                let size = Self::int_arg("vtex", args, 5)?;
                let tx = Self::int_arg("vtex", args, 6)?;
                let start = Self::number_arg("vtex", args, 7)?;
                let step = Self::number_arg("vtex", args, 8)?;
                let texture = texture.borrow();
                self.platform
                    .vtex(x, y0, y1, &texture, base, size, tx, start, step)?;
                Ok(Value::Nil)
            }
            BUILTIN_STR => {
                Self::require_arity("str", args, &[1])?;
                Ok(Value::str(args[0].to_string()))
            }
            BUILTIN_SAVE_PPM => {
                Self::require_arity("save_ppm", args, &[1])?;
                self.platform
                    .save_ppm(Self::str_arg("save_ppm", args, 0)?)?;
                Ok(Value::Nil)
            }
            BUILTIN_ATAN2 => {
                Self::require_arity("atan2", args, &[2])?;
                let y = Self::number_arg("atan2", args, 0)?;
                let x = Self::number_arg("atan2", args, 1)?;
                Ok(Value::Number(y.atan2(x)))
            }
            other => Err(format!("Unknown builtin {other}")),
        }
    }

    fn index_number(func: &Function, ip: usize, index: &Value) -> Result<usize, RuntimeError> {
        let Value::Number(number) = index else {
            let line = func.chunk.lines.get(ip).copied().unwrap_or(0);
            return Err(RuntimeError {
                function: func.name.clone(),
                line,
                message: format!("Index must be a number, got {}", index.type_name()),
            });
        };
        if !number.is_finite() || number.fract() != 0.0 || *number < 0.0 {
            return Err(RuntimeError {
                function: func.name.clone(),
                line: func.chunk.lines.get(ip).copied().unwrap_or(0),
                message: format!("Index must be a non-negative integer, got {number}"),
            });
        }
        Ok(*number as usize)
    }

    fn index_value(
        &self,
        func: &Function,
        ip: usize,
        target: &Value,
        index: &Value,
    ) -> Result<Value, RuntimeError> {
        match target {
            Value::Array(items) => {
                let position = Self::index_number(func, ip, index)?;
                let items = items.borrow();
                items.get(position).cloned().ok_or_else(|| {
                    self.error(
                        func,
                        ip,
                        format!(
                            "Array index {} is out of bounds (length {})",
                            position,
                            items.len()
                        ),
                    )
                })
            }
            Value::Str(text) => {
                let position = Self::index_number(func, ip, index)?;
                let length = text.chars().count();
                text.chars()
                    .nth(position)
                    .map(|ch| Value::str(ch.to_string()))
                    .ok_or_else(|| {
                        self.error(
                            func,
                            ip,
                            format!(
                                "String index {} is out of bounds (length {})",
                                position, length
                            ),
                        )
                    })
            }
            other => Err(self.error(
                func,
                ip,
                format!(
                    "Cannot index a value of type {} (only arrays and strings can be indexed)",
                    other.type_name()
                ),
            )),
        }
    }

    fn set_index_value(
        &self,
        func: &Function,
        ip: usize,
        target: &Value,
        index: &Value,
        value: Value,
    ) -> Result<(), RuntimeError> {
        let Value::Array(items) = target else {
            return Err(self.error(
                func,
                ip,
                format!(
                    "Cannot assign to an index of type {} (only arrays can be modified)",
                    target.type_name()
                ),
            ));
        };
        let position = Self::index_number(func, ip, index)?;
        let mut items = items.borrow_mut();
        let length = items.len();
        let Some(slot) = items.get_mut(position) else {
            return Err(self.error(
                func,
                ip,
                format!("Array index {position} is out of bounds (length {length})"),
            ));
        };
        *slot = value;
        Ok(())
    }

    fn take_args(
        &mut self,
        func: &Function,
        ip: usize,
        argc: u8,
    ) -> Result<Vec<Value>, RuntimeError> {
        let count = argc as usize;
        if self.stack.len() < count {
            return Err(self.error(func, ip, "Stack underflow"));
        }
        let start = self.stack.len() - count;
        Ok(self.stack.drain(start..).collect())
    }

    fn execute(&mut self) -> Result<(), RuntimeError> {
        loop {
            let frame_index = self.frames.len() - 1;
            let func = self.frames[frame_index].func.clone();
            let ip = self.frames[frame_index].ip;

            let Some(op) = func.chunk.code.get(ip).copied() else {
                return Err(self.error(&func, ip, "Unexpected end of bytecode"));
            };
            self.frames[frame_index].ip += 1;

            match op {
                Op::Const(index) => {
                    let value = func.chunk.constants[index as usize].clone();
                    self.stack.push(value);
                }
                Op::Nil => self.stack.push(Value::Nil),
                Op::True => self.stack.push(Value::Bool(true)),
                Op::False => self.stack.push(Value::Bool(false)),
                Op::Pop => {
                    self.pop();
                }
                Op::Dup => {
                    let value = self.stack.last().cloned().unwrap_or(Value::Nil);
                    self.stack.push(value);
                }
                Op::Dup2 => {
                    if self.stack.len() < 2 {
                        return Err(self.error(&func, ip, "Stack underflow"));
                    }
                    let len = self.stack.len();
                    let a = self.stack[len - 2].clone();
                    let b = self.stack[len - 1].clone();
                    self.stack.push(a);
                    self.stack.push(b);
                }
                Op::GetLocal(slot) => {
                    let value = match self.frames[frame_index].locals.get(slot as usize) {
                        Some(value) => value.clone(),
                        None => {
                            return Err(self.error(
                                &func,
                                ip,
                                format!("Local slot {slot} is not defined"),
                            ));
                        }
                    };
                    self.stack.push(value);
                }
                Op::SetLocal(slot) => {
                    let value = self.pop();
                    if slot as usize >= self.frames[frame_index].locals.len() {
                        return Err(self.error(
                            &func,
                            ip,
                            format!("Local slot {slot} is not defined"),
                        ));
                    }
                    self.frames[frame_index].locals[slot as usize] = value;
                }
                Op::MakeArray(count) => {
                    let count = count as usize;
                    if self.stack.len() < count {
                        return Err(self.error(&func, ip, "Stack underflow"));
                    }
                    let start = self.stack.len() - count;
                    let items: Vec<Value> = self.stack.drain(start..).collect();
                    self.stack.push(Value::array(items));
                }
                Op::GetIndex => {
                    let index = self.pop();
                    let target = self.pop();
                    let value = self.index_value(&func, ip, &target, &index)?;
                    self.stack.push(value);
                }
                Op::SetIndex => {
                    let value = self.pop();
                    let index = self.pop();
                    let target = self.pop();
                    self.set_index_value(&func, ip, &target, &index, value)?;
                }
                Op::MakeRecord(pairs) => {
                    let pairs = pairs as usize;
                    if self.stack.len() < pairs * 2 {
                        return Err(self.error(&func, ip, "Stack underflow"));
                    }
                    let start = self.stack.len() - pairs * 2;
                    let raw: Vec<Value> = self.stack.drain(start..).collect();
                    let mut fields = Vec::with_capacity(pairs);
                    let mut iter = raw.into_iter();
                    while let (Some(key), Some(value)) = (iter.next(), iter.next()) {
                        let Value::Str(key) = key else {
                            return Err(self.error(
                                &func,
                                ip,
                                "Record field names must be strings",
                            ));
                        };
                        fields.push((key.to_string(), value));
                    }
                    self.stack.push(Value::record(fields));
                }
                Op::GetField(name_index) => {
                    let name = Self::constant_str(&func, name_index).to_string();
                    let target = self.pop();
                    if !matches!(target, Value::Record(_)) {
                        return Err(self.error(
                            &func,
                            ip,
                            format!(
                                "Cannot read field '{name}' of a value of type {} (only records have fields)",
                                target.type_name()
                            ),
                        ));
                    }
                    match target.field(&name) {
                        Some(value) => self.stack.push(value),
                        None => {
                            return Err(self.error(
                                &func,
                                ip,
                                format!("Record has no field '{name}'"),
                            ));
                        }
                    }
                }
                Op::SetField(name_index) => {
                    let name = Self::constant_str(&func, name_index).to_string();
                    let value = self.pop();
                    let target = self.pop();
                    if !target.set_field(&name, value) {
                        return Err(self.error(
                            &func,
                            ip,
                            format!(
                                "Cannot set field '{name}' on a value of type {} (only records have fields)",
                                target.type_name()
                            ),
                        ));
                    }
                }
                Op::RangeCheck(inclusive) => {
                    let limit = self.pop();
                    let counter = self.pop();
                    match (counter, limit) {
                        (Value::Number(counter), Value::Number(limit)) => {
                            let keep = if inclusive {
                                counter <= limit
                            } else {
                                counter < limit
                            };
                            self.stack.push(Value::Bool(keep));
                        }
                        (counter, limit) => {
                            return Err(self.error(
                                &func,
                                ip,
                                format!(
                                    "for loop range bounds must be numbers, got {} and {}",
                                    counter.type_name(),
                                    limit.type_name()
                                ),
                            ));
                        }
                    }
                }
                Op::DefineLocal(slot) => {
                    let value = self.pop();
                    let locals = &mut self.frames[frame_index].locals;
                    if locals.len() != slot as usize {
                        return Err(self.error(&func, ip, "Local slot mismatch"));
                    }
                    locals.push(value);
                }
                Op::PopLocals(count) => {
                    let locals = &mut self.frames[frame_index].locals;
                    if count as usize > locals.len() {
                        return Err(self.error(&func, ip, "Local stack underflow"));
                    }
                    locals.truncate(locals.len() - count as usize);
                }
                Op::GetGlobal(index) => {
                    let name = Self::constant_str(&func, index);
                    match self.globals.get(name).cloned() {
                        Some(value) => self.stack.push(value),
                        None => {
                            return Err(self.error(
                                &func,
                                ip,
                                format!("Undefined variable '{name}'"),
                            ));
                        }
                    }
                }
                Op::DefineGlobal(index) => {
                    let name = Self::constant_str(&func, index).to_string();
                    let value = self.pop();
                    self.globals.insert(name, value);
                }
                Op::SetGlobal(index) => {
                    let name = Self::constant_str(&func, index).to_string();
                    let value = self.pop();
                    if let Some(slot) = self.globals.get_mut(&name) {
                        *slot = value;
                    } else {
                        return Err(self.error(&func, ip, format!("Undefined variable '{name}'")));
                    }
                }
                Op::Add => {
                    let b = self.pop();
                    let a = self.pop();
                    match (a, b) {
                        (Value::Number(a), Value::Number(b)) => {
                            self.stack.push(Value::Number(a + b));
                        }
                        (Value::Str(a), Value::Str(b)) => {
                            let mut text = String::with_capacity(a.len() + b.len());
                            text.push_str(&a);
                            text.push_str(&b);
                            self.stack.push(Value::Str(text.into()));
                        }
                        (a, b) => {
                            return Err(self.error(
                                &func,
                                ip,
                                format!(
                                    "Operator '+' expects two numbers or two strings, got {} and {}",
                                    a.type_name(),
                                    b.type_name()
                                ),
                            ));
                        }
                    }
                }
                Op::Sub => {
                    let (a, b) = self.binary_numbers(&func, ip, "-")?;
                    self.stack.push(Value::Number(a - b));
                }
                Op::Mul => {
                    let (a, b) = self.binary_numbers(&func, ip, "*")?;
                    self.stack.push(Value::Number(a * b));
                }
                Op::Div => {
                    let (a, b) = self.binary_numbers(&func, ip, "/")?;
                    if b == 0.0 {
                        return Err(self.error(&func, ip, "Division by zero"));
                    }
                    self.stack.push(Value::Number(a / b));
                }
                Op::Mod => {
                    let (a, b) = self.binary_numbers(&func, ip, "%")?;
                    if b == 0.0 {
                        return Err(self.error(&func, ip, "Division by zero in '%'"));
                    }
                    self.stack.push(Value::Number(a % b));
                }
                Op::Neg => {
                    let value = self.pop();
                    match value {
                        Value::Number(number) => self.stack.push(Value::Number(-number)),
                        other => {
                            return Err(self.error(
                                &func,
                                ip,
                                format!("Operator '-' expects a number, got {}", other.type_name()),
                            ));
                        }
                    }
                }
                Op::Not => {
                    let value = self.pop();
                    self.stack.push(Value::Bool(!value.is_truthy()));
                }
                Op::Eq => {
                    let b = self.pop();
                    let a = self.pop();
                    self.stack.push(Value::Bool(a.equals(&b)));
                }
                Op::Ne => {
                    let b = self.pop();
                    let a = self.pop();
                    self.stack.push(Value::Bool(!a.equals(&b)));
                }
                Op::Lt => {
                    let cmp = |a: &Value, b: &Value| match (a, b) {
                        (Value::Number(a), Value::Number(b)) => Some(a < b),
                        (Value::Str(a), Value::Str(b)) => Some(a < b),
                        _ => None,
                    };
                    self.compare(&func, ip, "<", cmp)?;
                }
                Op::Le => {
                    let cmp = |a: &Value, b: &Value| match (a, b) {
                        (Value::Number(a), Value::Number(b)) => Some(a <= b),
                        (Value::Str(a), Value::Str(b)) => Some(a <= b),
                        _ => None,
                    };
                    self.compare(&func, ip, "<=", cmp)?;
                }
                Op::Gt => {
                    let cmp = |a: &Value, b: &Value| match (a, b) {
                        (Value::Number(a), Value::Number(b)) => Some(a > b),
                        (Value::Str(a), Value::Str(b)) => Some(a > b),
                        _ => None,
                    };
                    self.compare(&func, ip, ">", cmp)?;
                }
                Op::Ge => {
                    let cmp = |a: &Value, b: &Value| match (a, b) {
                        (Value::Number(a), Value::Number(b)) => Some(a >= b),
                        (Value::Str(a), Value::Str(b)) => Some(a >= b),
                        _ => None,
                    };
                    self.compare(&func, ip, ">=", cmp)?;
                }
                Op::Jump(target) => {
                    self.frames[frame_index].ip = target;
                }
                Op::JumpIfFalse(target) => {
                    if !self.pop().is_truthy() {
                        self.frames[frame_index].ip = target;
                    }
                }
                Op::JumpIfTrue(target) => {
                    if self.pop().is_truthy() {
                        self.frames[frame_index].ip = target;
                    }
                }
                Op::Call(name_index, argc) => {
                    let name = Self::constant_str(&func, name_index).to_string();
                    let args = self.take_args(&func, ip, argc)?;
                    let Some(callee) = self.functions.get(&name).cloned() else {
                        return Err(self.error(&func, ip, format!("Undefined function '{name}'")));
                    };
                    if callee.arity != argc {
                        return Err(self.error(
                            &func,
                            ip,
                            format!(
                                "Function '{name}' expects {} argument(s), got {}",
                                callee.arity, argc
                            ),
                        ));
                    }
                    self.frames.push(Frame {
                        func: callee,
                        ip: 0,
                        locals: args,
                    });
                }
                Op::CallBuiltin(id, argc) => {
                    let args = self.take_args(&func, ip, argc)?;
                    let result = self
                        .call_builtin(id, &args)
                        .map_err(|message| self.error(&func, ip, message))?;
                    self.stack.push(result);
                }
                Op::Return => {
                    let result = self.pop();
                    self.frames.pop();
                    if self.frames.is_empty() {
                        return Ok(());
                    }
                    self.stack.push(result);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::compile;
    use crate::lexer::lex;
    use crate::parser::parse;

    fn run(source: &str) -> Result<(), crate::RunError> {
        let mut vm = VM::new();
        crate::run_source(&mut vm, source)
    }

    fn runtime_error(source: &str) -> RuntimeError {
        let tokens = lex(source).unwrap();
        let program = parse(&tokens).unwrap();
        let compiled = compile(&program).unwrap();
        VM::new().run(compiled).unwrap_err()
    }

    #[test]
    fn reports_runtime_errors_with_function_and_line() {
        let error = runtime_error("fn f(x) {\n  return x + \"s\";\n}\nprint(f(1));");
        assert_eq!(error.function, "f");
        assert_eq!(error.line, 2);
        assert!(error.message.contains("Operator '+'"));
    }

    #[test]
    fn division_by_zero_is_an_error() {
        assert!(
            runtime_error("print(1 / 0);")
                .message
                .contains("Division by zero")
        );
        assert!(
            runtime_error("print(1 % 0);")
                .message
                .contains("Division by zero")
        );
    }

    #[test]
    fn arity_and_undefined_are_errors() {
        assert!(
            runtime_error("fn f(a) { return a; } f();")
                .message
                .contains("expects 1")
        );
        assert!(
            runtime_error("nope = 1;")
                .message
                .contains("Undefined variable 'nope'")
        );
        assert!(
            runtime_error("missing();")
                .message
                .contains("Undefined function 'missing'")
        );
        assert!(
            runtime_error("clock(1);")
                .message
                .contains("takes no arguments")
        );
    }

    #[test]
    fn keeps_globals_between_runs_for_the_repl() {
        let mut vm = VM::new();
        crate::run_source(&mut vm, "let counter = 1;").unwrap();
        crate::run_source(&mut vm, "counter = counter + 4;").unwrap();
        assert!(crate::run_source(&mut vm, "print(counter);").is_ok());
        assert!(run("print(counter);").is_err());
    }
}
