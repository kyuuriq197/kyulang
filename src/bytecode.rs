use crate::value::Value;

/// Bytecode instructions for the kyu VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Const(u16),
    Nil,
    True,
    False,
    Pop,
    Dup,
    /// Duplicate the top two stack values: `a b` -> `a b a b`.
    Dup2,

    GetLocal(u8),
    SetLocal(u8),
    DefineLocal(u8),
    /// Drop the top `n` locals when leaving a block.
    PopLocals(u8),

    GetGlobal(u16),
    SetGlobal(u16),
    DefineGlobal(u16),

    /// Pop `n` values and push a new array containing them.
    MakeArray(u16),
    /// Pop an index and a target, push `target[index]`.
    GetIndex,
    /// Pop a value, an index and a target, store `target[index] = value`.
    SetIndex,
    /// Pop `pairs` key/value pairs and push a new record.
    MakeRecord(u16),
    /// Pop a target, push its field named by the string constant.
    GetField(u16),
    /// Pop a value and a target, store `target.name = value`.
    SetField(u16),
    /// Pop a limit and a counter, push `counter < limit` (or `<=` when true).
    /// Both must be numbers.
    RangeCheck(bool),

    Add,
    Sub,
    Mul,
    Div,
    Mod,

    Neg,
    Not,

    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,

    Jump(usize),
    JumpIfFalse(usize),
    JumpIfTrue(usize),

    /// Call a user function: constant index of its name, argument count.
    Call(u16, u8),
    /// Call a builtin: builtin id, argument count.
    CallBuiltin(u8, u8),
    Return,
}

#[derive(Clone, Debug, Default)]
pub struct Chunk {
    pub code: Vec<Op>,
    pub lines: Vec<usize>,
    pub constants: Vec<Value>,
}

impl Chunk {
    pub fn emit(&mut self, op: Op, line: usize) -> usize {
        let index = self.code.len();
        self.code.push(op);
        self.lines.push(line);
        index
    }

    pub fn emit_jump(&mut self, op: Op, line: usize) -> usize {
        self.emit(op, line)
    }

    /// Point a previously emitted jump at the current end of the chunk.
    pub fn patch_jump(&mut self, index: usize) {
        let target = self.code.len();
        match &mut self.code[index] {
            Op::Jump(slot) | Op::JumpIfFalse(slot) | Op::JumpIfTrue(slot) => *slot = target,
            other => unreachable!("patch_jump called on non-jump instruction {other:?}"),
        }
    }
}

#[derive(Debug)]
pub struct Function {
    pub name: String,
    pub arity: u8,
    pub chunk: Chunk,
}

pub const BUILTIN_PRINT: u8 = 0;
pub const BUILTIN_CLOCK: u8 = 1;
pub const BUILTIN_WINDOW: u8 = 2;
pub const BUILTIN_PRESENT: u8 = 3;
pub const BUILTIN_CLEAR: u8 = 4;
pub const BUILTIN_PIXEL: u8 = 5;
pub const BUILTIN_PIXEL_AT: u8 = 6;
pub const BUILTIN_RECT: u8 = 7;
pub const BUILTIN_HLINE: u8 = 8;
pub const BUILTIN_VLINE: u8 = 9;
pub const BUILTIN_LINE: u8 = 10;
pub const BUILTIN_KEY_DOWN: u8 = 11;
pub const BUILTIN_KEY_PRESSED: u8 = 12;
pub const BUILTIN_SET_FPS: u8 = 13;
pub const BUILTIN_SET_TITLE: u8 = 14;
pub const BUILTIN_SQRT: u8 = 15;
pub const BUILTIN_SIN: u8 = 16;
pub const BUILTIN_COS: u8 = 17;
pub const BUILTIN_FLOOR: u8 = 18;
pub const BUILTIN_ABS: u8 = 19;
pub const BUILTIN_MIN: u8 = 20;
pub const BUILTIN_MAX: u8 = 21;
pub const BUILTIN_LEN: u8 = 22;
pub const BUILTIN_PUSH: u8 = 23;
pub const BUILTIN_POP: u8 = 24;
pub const BUILTIN_TEXT: u8 = 25;
pub const BUILTIN_VTEX: u8 = 26;
pub const BUILTIN_STR: u8 = 27;
pub const BUILTIN_SAVE_PPM: u8 = 28;
pub const BUILTIN_ATAN2: u8 = 29;

pub const BUILTIN_NAMES: &[&str] = &[
    "print",
    "clock",
    "window",
    "present",
    "clear",
    "pixel",
    "pixel_at",
    "rect",
    "hline",
    "vline",
    "line",
    "key_down",
    "key_pressed",
    "set_fps",
    "set_title",
    "sqrt",
    "sin",
    "cos",
    "floor",
    "abs",
    "min",
    "max",
    "len",
    "push",
    "pop",
    "text",
    "vtex",
    "str",
    "save_ppm",
    "atan2",
];

pub fn builtin_id(name: &str) -> Option<u8> {
    BUILTIN_NAMES
        .iter()
        .position(|builtin| *builtin == name)
        .map(|index| index as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_ids_match_their_names() {
        let pairs = [
            ("print", BUILTIN_PRINT),
            ("clock", BUILTIN_CLOCK),
            ("window", BUILTIN_WINDOW),
            ("present", BUILTIN_PRESENT),
            ("clear", BUILTIN_CLEAR),
            ("pixel", BUILTIN_PIXEL),
            ("pixel_at", BUILTIN_PIXEL_AT),
            ("rect", BUILTIN_RECT),
            ("hline", BUILTIN_HLINE),
            ("vline", BUILTIN_VLINE),
            ("line", BUILTIN_LINE),
            ("key_down", BUILTIN_KEY_DOWN),
            ("key_pressed", BUILTIN_KEY_PRESSED),
            ("set_fps", BUILTIN_SET_FPS),
            ("set_title", BUILTIN_SET_TITLE),
            ("sqrt", BUILTIN_SQRT),
            ("sin", BUILTIN_SIN),
            ("cos", BUILTIN_COS),
            ("floor", BUILTIN_FLOOR),
            ("abs", BUILTIN_ABS),
            ("min", BUILTIN_MIN),
            ("max", BUILTIN_MAX),
            ("len", BUILTIN_LEN),
            ("push", BUILTIN_PUSH),
            ("pop", BUILTIN_POP),
            ("text", BUILTIN_TEXT),
            ("vtex", BUILTIN_VTEX),
            ("str", BUILTIN_STR),
            ("save_ppm", BUILTIN_SAVE_PPM),
            ("atan2", BUILTIN_ATAN2),
        ];
        assert_eq!(pairs.len(), BUILTIN_NAMES.len());
        for (name, id) in pairs {
            assert_eq!(builtin_id(name), Some(id), "{name}");
            assert_eq!(BUILTIN_NAMES[id as usize], name);
        }
    }
}
