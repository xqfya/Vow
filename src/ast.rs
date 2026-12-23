use crate::lexer::Span;

#[derive(Clone, Debug)]
/// A function type is named by its signature: `vow:` + one letter per parameter
/// (b, m or o for its mode) + `:` + effects. Its last argument is the result.
/// `extern:` is a C function pointer, laid out the same way without modes.
/// `Array#8` is an array of eight.
pub struct TypeExpr {
    pub name: String,
    pub args: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Read-only access; the default.
    Borrow,
    /// Exclusive, mutable access.
    Mut,
    /// Ownership is transferred.
    Own,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: Ex,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Add, Sub, Mul, Div, Rem,
    WAdd, WSub, WMul,
    And, Or, BitAnd, BitOr, BitXor, Shl, Shr,
    Eq, Ne, Lt, Le, Gt, Ge,
}

#[derive(Clone, Debug)]
pub enum Part {
    Lit(Vec<u8>),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub mode: Mode,
    pub expr: Expr,
}

#[derive(Clone, Debug)]
pub enum Ex {
    Int(i128),
    Float(String),
    Byte(u8),
    Bool(bool),
    Str(Vec<Part>),
    Name(String),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    BitNot(Box<Expr>),
    Deref(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    Call(String, Vec<Arg>),
    Method(Box<Expr>, String, Vec<Arg>),
    /// Calls the function an expression evaluates to.
    Apply(Box<Expr>, Vec<Arg>),
    /// `|x, y| body`, with an optional result type.
    Closure(Vec<CParam>, Option<TypeExpr>, Box<Expr>),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Struct(String, Vec<(String, Expr)>),
    List(Vec<Expr>),
    If(Box<Expr>, Block, Option<Box<Expr>>),
    Match(Mode, Box<Expr>, Vec<(Pat, Expr)>),
    Block(Block),
    Unsafe(Block),
    Cast(Box<Expr>, TypeExpr, bool),
    Try(Box<Expr>),
    /// Runs a call on its own thread.
    Spawn(Box<Expr>),
    Return(Option<Box<Expr>>),
    Break,
    Continue,
}

/// A closure parameter; without a type, the mode is unknown too.
#[derive(Clone, Debug)]
pub struct CParam {
    pub name: String,
    pub ty: Option<(Mode, TypeExpr)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Pat {
    pub kind: Pk,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Pk {
    Wild,
    Bind(String),
    Variant(String, Vec<Pat>),
    Int(i128),
    Bool(bool),
    Str(Vec<u8>),
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    /// Whether the last statement is an expression giving the block its value.
    pub tail: bool,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: St,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum St {
    Let { name: String, mutable: bool, ty: Option<TypeExpr>, init: Expr },
    Assign(Expr, Option<Op>, Expr),
    While(Expr, Block),
    /// The flag marks a parallel loop.
    ForRange(String, Expr, Expr, Block, bool),
    /// Index variable, item variable, mode, list, body, parallel.
    ForEach(Option<String>, String, Mode, Expr, Block, bool),
    Expr(Expr),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FnKind {
    Normal,
    Builtin,
    Extern,
    /// Declared by a pact, without a body.
    Required,
}

/// `T: Pact`.
#[derive(Clone, Debug)]
pub struct Bound {
    pub param: String,
    pub pact: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub mode: Mode,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub id: usize,
    pub name: String,
    pub generics: Vec<String>,
    pub bounds: Vec<Bound>,
    /// What `Self` means, inside `Type keeps Pact`.
    pub self_ty: Option<TypeExpr>,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub effects: Vec<String>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    pub body: Option<Block>,
    pub kind: FnKind,
    /// Only callable inside `unsafe { ... }`.
    pub danger: bool,
    /// For `extern`: the library it is in, its name there, and whether it takes
    /// any number of further arguments.
    pub link: Option<String>,
    pub symbol: Option<String>,
    pub variadic: bool,
    pub span: Span,
}

/// How a type is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    Vow,
    /// `extern record`: exactly as C would.
    C,
    /// `extern record` without fields: only C knows what is inside.
    Opaque,
}

#[derive(Clone, Debug)]
pub struct AdtDecl {
    pub name: String,
    pub generics: Vec<String>,
    pub is_enum: bool,
    pub layout: Layout,
    /// A struct is stored as a single variant.
    pub variants: Vec<(String, Vec<(String, TypeExpr)>)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct PactDecl {
    pub name: String,
    pub fns: Vec<FnDecl>,
    pub span: Span,
}

/// `Type<T: Bound> keeps Pact { ... }`.
#[derive(Clone, Debug)]
pub struct KeepDecl {
    pub pact: String,
    pub generics: Vec<String>,
    pub bounds: Vec<Bound>,
    pub ty: TypeExpr,
    pub fns: Vec<FnDecl>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Item {
    Pact(PactDecl),
    Keep(KeepDecl),
    Fn(FnDecl),
    Adt(AdtDecl),
    Const(String, TypeExpr, Expr, Span),
    Import(String, Span),
}
