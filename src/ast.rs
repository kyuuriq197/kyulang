#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    Str(String),
    Bool(bool),
    Nil,
    Var {
        name: String,
        line: usize,
    },
    Unary {
        op: UnaryOp,
        right: Box<Expr>,
        line: usize,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
        line: usize,
    },
    Call {
        name: String,
        args: Vec<Expr>,
        line: usize,
    },
    Array {
        items: Vec<Expr>,
        line: usize,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        line: usize,
    },
    /// `target.name`
    Field {
        target: Box<Expr>,
        name: String,
        line: usize,
    },
    /// `{ name: value, ... }`
    Record {
        fields: Vec<(String, Expr)>,
        line: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let {
        name: String,
        value: Expr,
        line: usize,
    },
    Assign {
        name: String,
        value: Expr,
        line: usize,
    },
    /// `target[index] = value;`
    SetIndex {
        target: Expr,
        index: Expr,
        value: Expr,
        line: usize,
    },
    /// `target.name = value;`
    SetField {
        target: Expr,
        name: String,
        value: Expr,
        line: usize,
    },
    /// `target op= value;` for variables, `target[index]` and `target.name`.
    CompoundAssign {
        target: Expr,
        op: BinaryOp,
        value: Expr,
        line: usize,
    },
    /// `for var in start..end { body }` (`..=` includes `end`).
    ForRange {
        var: String,
        start: Expr,
        end: Expr,
        inclusive: bool,
        body: Vec<Stmt>,
        line: usize,
    },
    /// `for var in iterable { body }` — iterates array elements or string chars.
    ForEach {
        var: String,
        iter: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    Break {
        line: usize,
    },
    Continue {
        line: usize,
    },
    If {
        cond: Expr,
        then_branch: Vec<Stmt>,
        else_branch: Vec<Stmt>,
        line: usize,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    Return {
        value: Option<Expr>,
        line: usize,
    },
    Expr(Expr),
    Block(Vec<Stmt>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Program {
    pub functions: Vec<FnDecl>,
    pub statements: Vec<Stmt>,
}
