//! Name resolution, types, effects and generics. Generic functions are
//! instantiated per set of concrete types, and each instance is checked.

use crate::ast::*;
use crate::lexer::*;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IntK {
    pub signed: bool,
    pub bits: u8,
}
pub const I64: IntK = IntK { signed: true, bits: 64 };
pub const U8: IntK = IntK { signed: false, bits: 8 };

impl IntK {
    pub fn range(self) -> (i128, i128) {
        if self.signed {
            (-(1i128 << (self.bits - 1)), (1i128 << (self.bits - 1)) - 1)
        } else {
            (0, (1i128 << self.bits) - 1)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Int(IntK),
    Float,
    F32,
    Bool,
    Str,
    Unit,
    Never,
    List(Box<Ty>),
    Box(Box<Ty>),
    /// A running thread and its eventual result.
    Task(Box<Ty>),
    Channel(Box<Ty>),
    /// A pointer that may be null; the second kind may write.
    Ptr(Box<Ty>),
    MutPtr(Box<Ty>),
    /// A shared pointer that calls a C function when its last copy goes.
    Handle(Box<Ty>),
    Array(Box<Ty>, i128),
    Adt(String, Vec<Ty>),
    /// A C function pointer: parameter types, then the result.
    CFn(Vec<Ty>),
    /// Signature as in `TypeExpr`; parameter types, then the result.
    Fn(String, Vec<Ty>),
    /// A type parameter, while a generic function itself is being checked.
    Param(String),
}

impl Ty {
    pub fn head(&self) -> (String, &[Ty]) {
        let s = match self {
            Ty::Int(k) if *k == I64 => "Int".into(),
            Ty::Int(k) => format!("{}{}", if k.signed { "I" } else { "U" }, k.bits),
            Ty::Float => "Float".into(),
            Ty::F32 => "F32".into(),
            Ty::Bool => "Bool".into(),
            Ty::Str => "String".into(),
            Ty::Unit => "Unit".into(),
            Ty::Never => "Never".into(),
            Ty::List(t) => return ("List".into(), std::slice::from_ref(t)),
            Ty::Box(t) => return ("Box".into(), std::slice::from_ref(t)),
            Ty::Task(t) => return ("Task".into(), std::slice::from_ref(t)),
            Ty::Channel(t) => return ("Channel".into(), std::slice::from_ref(t)),
            Ty::Ptr(t) => return ("Ptr".into(), std::slice::from_ref(t)),
            Ty::MutPtr(t) => return ("MutPtr".into(), std::slice::from_ref(t)),
            Ty::Handle(t) => return ("Handle".into(), std::slice::from_ref(t)),
            Ty::Array(t, n) => return (format!("Array#{n}"), std::slice::from_ref(t)),
            Ty::CFn(a) => return ("extern:".into(), a),
            Ty::Adt(n, a) | Ty::Fn(n, a) => return (n.clone(), a),
            Ty::Param(n) => format!("'{n}"),
        };
        (s, &[])
    }
    pub fn is_float(&self) -> bool {
        matches!(self, Ty::Float | Ty::F32)
    }
    /// What a C pointer of this type points to.
    pub fn raw(&self) -> Option<&Ty> {
        match self {
            Ty::Ptr(t) | Ty::MutPtr(t) => Some(t),
            _ => None,
        }
    }
    fn depth(&self) -> usize {
        1 + self.head().1.iter().map(|t| t.depth()).max().unwrap_or(0)
    }
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (n, a) = self.head();
        write!(f, "{}", type_text(&n, &a.iter().map(|t| t.to_string()).collect::<Vec<_>>()))
    }
}

/// How a type is written in messages.
fn type_text(n: &str, a: &[String]) -> String {
    if n.starts_with("vow:") {
        let mut ps = Vec::new();
        for (m, t) in modes(n).iter().zip(a) {
            ps.push(format!("{}{t}", mode_text(*m)));
        }
        let ret = if a[a.len() - 1] == "Unit" { String::new() } else { format!(" -> {}", a[a.len() - 1]) };
        let es = effects(n);
        let uses = if es.is_empty() { String::new() } else { format!(" uses {}", es.join(", ")) };
        return format!("vow({}){ret}{uses}", ps.join(", "));
    }
    if n == "extern:" {
        let (ret, ps) = a.split_last().unwrap();
        return format!("extern vow({}){}", ps.join(", "), if ret == "Unit" { String::new() } else { format!(" -> {ret}") });
    }
    if let Some(k) = n.strip_prefix("Array#") {
        return format!("Array<{}, {k}>", a[0]);
    }
    let n = n.trim_start_matches('\'');
    if a.is_empty() { n.into() } else { format!("{n}<{}>", a.join(", ")) }
}
fn expr_text(t: &TypeExpr) -> String {
    type_text(&t.name, &t.args.iter().map(expr_text).collect::<Vec<_>>())
}
fn mode_text(m: Mode) -> &'static str {
    match m {
        Mode::Borrow => "",
        Mode::Mut => "edit ",
        Mode::Own => "take ",
    }
}
/// Parameter modes of a function signature.
pub fn modes(sig: &str) -> Vec<Mode> {
    let m = |c| match c {
        'm' => Mode::Mut,
        'o' => Mode::Own,
        _ => Mode::Borrow,
    };
    sig.split(':').nth(1).unwrap().chars().map(m).collect()
}
fn effects(sig: &str) -> Vec<String> {
    sig.split(':').nth(2).unwrap().split(',').filter(|e| !e.is_empty()).map(str::to_string).collect()
}
fn signature(ms: &[Mode], es: &[String]) -> String {
    let m: String = ms.iter().map(|m| match m { Mode::Borrow => 'b', Mode::Mut => 'm', Mode::Own => 'o' }).collect();
    format!("vow:{m}:{}", es.join(","))
}
fn is_fn(t: &TypeExpr) -> bool {
    t.name.starts_with("vow:")
}
/// Replaces `Self` in a type.
fn with_self(t: &TypeExpr, me: &TypeExpr) -> TypeExpr {
    if t.name == "Self" {
        return TypeExpr { span: t.span, ..me.clone() };
    }
    TypeExpr { name: t.name.clone(), args: t.args.iter().map(|a| with_self(a, me)).collect(), span: t.span }
}
fn same_type(a: &TypeExpr, b: &TypeExpr) -> bool {
    let n = |t: &TypeExpr| if t.name == "I64" { "Int".to_string() } else { t.name.clone() };
    n(a) == n(b) && a.args.len() == b.args.len() && a.args.iter().zip(&b.args).all(|(x, y)| same_type(x, y))
}
fn fn_text(f: &FnDecl) -> String {
    let ps: Vec<_> = f.params.iter().map(|p| format!("{}: {}{}", p.name, mode_text(p.mode), expr_text(&p.ty))).collect();
    let ret = f.ret.as_ref().map_or(String::new(), |r| format!(" -> {}", expr_text(r)));
    let uses = if f.effects.is_empty() { String::new() } else { format!(" uses {}", f.effects.join(", ")) };
    format!("vow {}({}){ret}{uses}", f.name, ps.join(", "))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LK {
    Owned,
    /// Pointer to a value someone else owns.
    Ref,
    RefMut,
}

#[derive(Clone, Debug)]
pub struct Local {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub kind: LK,
}

#[derive(Clone, Debug)]
pub struct TExpr {
    pub kind: T,
    pub ty: Ty,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TPart {
    Lit(Vec<u8>),
    Expr(TExpr),
}

#[derive(Clone, Debug)]
pub enum T {
    Int(i128),
    Float(String),
    Bool(bool),
    Str(Vec<u8>),
    Interp(Vec<TPart>),
    Local(usize),
    Field(Box<TExpr>, usize),
    Index(Box<TExpr>, Box<TExpr>),
    Deref(Box<TExpr>),
    Neg(Box<TExpr>),
    Not(Box<TExpr>),
    BitNot(Box<TExpr>),
    Bin(Op, Box<TExpr>, Box<TExpr>),
    Call(usize, Vec<(Mode, TExpr)>),
    /// Struct literal or enum variant: variant index, (field index, value).
    Make(usize, Vec<(usize, TExpr)>),
    List(Vec<TExpr>),
    If(Box<TExpr>, Box<TExpr>, Option<Box<TExpr>>),
    Match(Mode, Box<TExpr>, Vec<(TPat, TExpr)>),
    Block(Vec<TStmt>, Option<Box<TExpr>>),
    Cast(Box<TExpr>, bool),
    Try(Box<TExpr>),
    /// Function instance and its arguments, all moved to the new thread.
    Spawn(usize, Vec<(Mode, TExpr)>),
    /// Calls a function value, which comes first in the list.
    Apply(Vec<(Mode, TExpr)>),
    /// Calls a C function pointer.
    CallPtr(Box<TExpr>, Vec<TExpr>),
    /// The C function pointer of a function instance.
    FnPtr(usize),
    Closure(Box<Closure>),
    Return(Option<Box<TExpr>>),
    Break,
    Continue,
}

#[derive(Clone, Debug)]
pub struct Closure {
    /// `Own` closures hold what they capture. The others only live for one
    /// call and point at it; `Mut` ones may change it.
    pub mode: Mode,
    /// Locals from `first` up to `end` belong to the closure.
    pub first: usize,
    pub end: usize,
    pub params: Vec<usize>,
    pub caps: Vec<usize>,
    pub ret: Ty,
    pub body: TExpr,
}

#[derive(Clone, Debug)]
pub enum TPat {
    Wild,
    Bind(usize),
    Variant(usize, Vec<TPat>, Ty),
    Int(i128),
    Bool(bool),
    Str(Vec<u8>),
}

#[derive(Clone, Debug)]
pub enum TStmt {
    Let(usize, TExpr),
    Assign(TExpr, Option<Op>, TExpr, Span),
    While(TExpr, TExpr),
    /// The flag marks a parallel loop.
    Range(usize, TExpr, TExpr, TExpr, bool),
    /// Index and item locals, mode, list, body, parallel.
    Each(Option<usize>, usize, Mode, TExpr, TExpr, bool),
    Expr(TExpr),
}

pub struct TFn {
    pub decl: Rc<FnDecl>,
    pub cname: String,
    pub targs: Vec<Ty>,
    pub params: Vec<usize>,
    pub locals: Vec<Local>,
    pub ret: Ty,
    pub body: Option<TExpr>,
    pub requires: Vec<TExpr>,
    pub ensures: Vec<TExpr>,
    /// Local holding the return value inside `ensures`.
    pub result: usize,
}

pub struct Adt {
    pub is_enum: bool,
    pub variants: Vec<(String, Vec<(String, Ty)>)>,
    pub copy: bool,
}

/// What is already known about a closure: its signature, then the types of its
/// parameters and result.
type Hint = (String, Vec<Option<Ty>>);

/// A closure being checked.
struct Frame {
    first: usize,
    owned: bool,
    /// Effects its type permits, if that type is known.
    allowed: Option<Vec<String>>,
    used: Vec<String>,
    caps: Vec<usize>,
}

#[derive(Default)]
pub struct Checker {
    pacts: HashMap<String, PactDecl>,
    keeps: Vec<Rc<KeepDecl>>,
    /// Checking generic functions as written, not for concrete types.
    pub general: bool,
    adts: HashMap<String, Rc<AdtDecl>>,
    fns: HashMap<String, Vec<Rc<FnDecl>>>,
    variants: HashMap<String, Vec<(String, usize)>>,
    consts: HashMap<String, (TypeExpr, Expr)>,
    info: HashMap<Ty, Option<Rc<Adt>>>,
    /// How many type layouts are being computed right now.
    nest: usize,
    /// Types behind a pointer, checked once the current layout is finished.
    pending: Vec<Ty>,
    pub insts: Vec<(Rc<FnDecl>, Vec<Ty>, Span)>,
    inst_ids: HashMap<(usize, Vec<Ty>), usize>,
    // Per-function state.
    locals: Vec<Local>,
    scopes: Vec<HashMap<String, usize>>,
    subst: HashMap<String, Ty>,
    ret: Ty0,
    effects: Vec<String>,
    fname: String,
    loops: Vec<bool>,
    /// `loops.len()` inside the innermost parallel loop, or 0 outside one.
    parallel: usize,
    contract: bool,
    /// How many `unsafe` blocks we are in.
    danger: usize,
    bounds: Vec<Bound>,
    frames: Vec<Frame>,
    /// Function parameters taken as `edit`. What they do may change variables
    /// of the caller, so they can only be called, or passed on as `edit`.
    loans: Vec<usize>,
    /// How the expression checked next will be passed, if it is a function.
    lending: Lend,
    /// False inside a closure whose result type is not known yet.
    ret_known: bool,
}
struct Lend(Mode);
impl Default for Lend {
    fn default() -> Self {
        Lend(Mode::Own)
    }
}

/// `Ty` with a default, for `Checker::default`.
pub struct Ty0(Ty);
impl Default for Ty0 {
    fn default() -> Self {
        Ty0(Ty::Unit)
    }
}

pub fn is_place(e: &TExpr) -> bool {
    matches!(e.kind, T::Local(_) | T::Field(..) | T::Index(..) | T::Deref(_))
}

fn builtin_ty(n: &str) -> Option<Ty> {
    let int = |signed, bits| Some(Ty::Int(IntK { signed, bits }));
    match n {
        "Int" | "I64" => int(true, 64),
        "I8" => int(true, 8),
        "I16" => int(true, 16),
        "I32" => int(true, 32),
        "U8" => int(false, 8),
        "U16" => int(false, 16),
        "U32" => int(false, 32),
        "U64" => int(false, 64),
        "Float" => Some(Ty::Float),
        "F32" => Some(Ty::F32),
        "Bool" => Some(Ty::Bool),
        "String" => Some(Ty::Str),
        "Unit" => Some(Ty::Unit),
        "Never" => Some(Ty::Never),
        _ => None,
    }
}

/// Built-in types that hold their argument behind a pointer.
pub fn pointer(n: &str) -> Option<fn(Box<Ty>) -> Ty> {
    match n {
        "List" => Some(Ty::List),
        "Box" => Some(Ty::Box),
        "Task" => Some(Ty::Task),
        "Channel" => Some(Ty::Channel),
        "Ptr" => Some(Ty::Ptr),
        "MutPtr" => Some(Ty::MutPtr),
        "Handle" => Some(Ty::Handle),
        _ => None,
    }
}

fn hint_of(want: Option<&Ty>) -> Option<Hint> {
    match want {
        Some(Ty::Fn(s, a)) => Some((s.clone(), a.iter().cloned().map(Some).collect())),
        _ => None,
    }
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let v = (diag + (ca != b[j]) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            diag = std::mem::replace(&mut row[j + 1], v);
        }
    }
    row[b.len()]
}

fn unknown<'a, X>(span: Span, what: &str, n: &str, names: impl Iterator<Item = &'a String>) -> Res<X> {
    let best = names.map(|c| (distance(n, c), c)).filter(|(d, c)| *d <= 2 && *d < c.len()).min();
    Err(Diag { span, msg: format!("unknown {what} `{n}`"), help: best.map(|(_, c)| format!("did you mean `{c}`?")) })
}

impl Checker {
    pub fn declare(&mut self, items: Vec<Item>) -> Vec<Diag> {
        let mut errs = Vec::new();
        let mut id = 0;
        let mut keeps = Vec::new();
        for it in items {
            let r = match it {
                Item::Fn(mut f) => {
                    id += 1;
                    f.id = id;
                    self.declare_fn(f)
                }
                Item::Adt(a) => {
                    if self.adts.contains_key(&a.name) || builtin_ty(&a.name).is_some() || pointer(&a.name).is_some() {
                        err(a.span, format!("type `{}` is already defined", a.name))
                    } else {
                        if a.is_enum {
                            for (i, (v, _)) in a.variants.iter().enumerate() {
                                self.variants.entry(v.clone()).or_default().push((a.name.clone(), i));
                            }
                        }
                        self.adts.insert(a.name.clone(), Rc::new(a));
                        Ok(())
                    }
                }
                Item::Const(n, t, e, s) => match self.consts.insert(n.clone(), (t, e)) {
                    Some(_) => err(s, format!("constant `{n}` is already defined")),
                    None => Ok(()),
                },
                Item::Import(..) => Ok(()),
                Item::Pact(p) => self.declare_pact(p, &mut id),
                Item::Keep(k) => {
                    keeps.push(k);
                    Ok(())
                }
            };
            errs.extend(r.err());
        }
        for k in keeps {
            errs.extend(self.declare_keep(k, &mut id).err());
        }
        let mut all: Vec<_> = self.fns.values().flatten().cloned().collect();
        all.sort_by_key(|f| f.id);
        for b in all.iter().flat_map(|f| &f.bounds) {
            if !self.pacts.contains_key(&b.pact) {
                errs.extend(unknown::<()>(b.span, "pact", &b.pact, self.pacts.keys()).err());
            }
        }
        errs
    }
    /// A pact's functions are generic over `Self`, so any type may use them as
    /// long as it keeps the pact. Its own versions are more specific and win.
    fn declare_pact(&mut self, p: PactDecl, id: &mut usize) -> Res<()> {
        if self.pacts.contains_key(&p.name) {
            return err(p.span, format!("pact `{}` is already defined", p.name));
        }
        for f in &p.fns {
            if !f.params.first().is_some_and(|q| q.ty.name == "Self") {
                return err_help(f.span, format!("the first parameter of `{}` must be `Self`", f.name), "a call finds the right version by the type of its first argument");
            }
            *id += 1;
            let bounds = vec![Bound { param: "Self".into(), pact: p.name.clone(), span: f.span }];
            self.declare_fn(FnDecl { id: *id, generics: vec!["Self".into()], bounds, ..f.clone() })?;
        }
        self.pacts.insert(p.name.clone(), p);
        Ok(())
    }
    fn declare_keep(&mut self, mut k: KeepDecl, id: &mut usize) -> Res<()> {
        let Some(p) = self.pacts.get(&k.pact).cloned() else {
            return unknown(k.span, "pact", &k.pact, self.pacts.keys());
        };
        if k.ty.name == "I64" {
            k.ty.name = "Int".into();
        }
        let n = k.ty.name.clone();
        let arity = match self.adts.get(&n) {
            Some(d) => d.generics.len(),
            None if pointer(&n).is_some() => 1,
            None if builtin_ty(&n).is_some() => 0,
            None => return unknown(k.ty.span, "type", &n, self.adts.keys()),
        };
        if arity != k.generics.len() {
            return err(k.ty.span, format!("`{n}` takes {arity} type argument(s), found {}", k.generics.len()));
        }
        if let Some(g) = k.generics.iter().find(|g| builtin_ty(g).is_some() || (k.span.file > 0 && self.adts.contains_key(*g))) {
            return err_help(k.ty.span, format!("`{g}` is a type, but this needs a type parameter"), format!("a pact is kept for every `{n}`, for example: {n}<T: {}> keeps {} {{ ... }}", p.name, p.name));
        }
        if self.keeps.iter().any(|o| o.pact == k.pact && o.ty.name == n) {
            return err(k.ty.span, format!("`{n}` already keeps `{}`", p.name));
        }
        for f in &p.fns {
            if f.kind == FnKind::Required && !k.fns.iter().any(|g| g.name == f.name) {
                return err_help(k.ty.span, format!("`{n}` does not define `{}`, which `{}` requires", f.name, p.name), format!("add `{}`", fn_text(f)));
            }
        }
        for mut f in std::mem::take(&mut k.fns) {
            let Some(want) = p.fns.iter().find(|g| g.name == f.name) else {
                return err(f.span, format!("`{}` is not part of `{}`", f.name, p.name));
            };
            for q in &mut f.params {
                q.ty = with_self(&q.ty, &k.ty);
            }
            f.ret = f.ret.map(|r| with_self(&r, &k.ty));
            let unit = TypeExpr { name: "Unit".into(), args: vec![], span: f.span };
            let ret = |r: &Option<TypeExpr>| with_self(r.as_ref().unwrap_or(&unit), &k.ty);
            let ok = f.params.len() == want.params.len()
                && f.params.iter().zip(&want.params).all(|(a, b)| a.mode == b.mode && same_type(&a.ty, &with_self(&b.ty, &k.ty)))
                && same_type(&ret(&f.ret), &ret(&want.ret))
                && f.effects.iter().all(|e| want.effects.contains(e));
            if !ok {
                return err_help(f.span, format!("`{}` does not fit the pact `{}`", f.name, p.name), format!("the pact says `{}`", fn_text(want)));
            }
            *id += 1;
            self.declare_fn(FnDecl { id: *id, generics: k.generics.clone(), bounds: k.bounds.clone(), self_ty: Some(k.ty.clone()), ..f })?;
        }
        self.keeps.push(Rc::new(k));
        Ok(())
    }
    /// Whether `t` keeps `pact`.
    fn keeps(&self, t: &Ty, pact: &str) -> bool {
        if let Ty::Param(n) = t {
            return self.bounds.iter().any(|b| b.param == *n && b.pact == pact);
        }
        let (n, args) = t.head();
        let Some(k) = self.keeps.iter().find(|k| k.pact == pact && k.ty.name == n) else { return false };
        k.bounds.iter().all(|b| {
            let i = k.generics.iter().position(|g| *g == b.param).unwrap();
            self.keeps(&args[i], &b.pact)
        })
    }
    fn keep_help(&self, t: &Ty, pact: &str) -> String {
        match t {
            Ty::Param(n) => format!("ask for it in the signature: `<{n}: {pact}>`"),
            _ => format!("add `{} keeps {pact} {{ ... }}`", t.head().0),
        }
    }
    fn declare_fn(&mut self, f: FnDecl) -> Res<()> {
        let head = |f: &FnDecl| f.params.first().map(|p| if f.generics.contains(&p.ty.name) { "*".to_string() } else { p.ty.name.clone() });
        let group = self.fns.entry(f.name.clone()).or_default();
        if group.iter().any(|g| head(g) == head(&f)) {
            return err_help(f.span, format!("function `{}` is already defined", f.name), "functions may share a name only if their first parameters have different types");
        }
        group.push(Rc::new(f));
        Ok(())
    }

    // ---- types ----

    fn resolve(&mut self, t: &TypeExpr, map: &HashMap<String, Ty>) -> Res<Ty> {
        if let Some(ty) = map.get(&t.name) {
            return Ok(ty.clone());
        }
        let arity = |n: usize| {
            if t.args.len() == n {
                Ok(())
            } else {
                err(t.span, format!("`{}` takes {n} type argument(s), found {}", t.name, t.args.len()))
            }
        };
        if let Some(ty) = builtin_ty(&t.name) {
            arity(0)?;
            return Ok(ty);
        }
        if let Some(make) = pointer(&t.name) {
            arity(1)?;
            // Only a pointer can refer to what C keeps to itself.
            if let Some(d) = self.adts.get(&t.args[0].name).filter(|d| d.layout == Layout::Opaque && matches!(t.name.as_str(), "Ptr" | "MutPtr" | "Handle") && !map.contains_key(&t.args[0].name)) {
                return Ok(make(Box::new(Ty::Adt(d.name.clone(), vec![]))));
            }
            // A pointer has a known size whatever it points to.
            let a = Box::new(if self.nest > 0 { self.resolve_name(&t.args[0], map)? } else { self.resolve(&t.args[0], map)? });
            return Ok(make(a));
        }
        if let Some(n) = t.name.strip_prefix("Array#") {
            let el = self.resolve(&t.args[0], map)?;
            if !self.is_copy(&el) || matches!(el, Ty::Unit | Ty::Never) {
                return err_help(t.span, format!("an `Array` cannot hold `{el}`"), "arrays are for numbers, pointers and other values that can simply be copied; use a `List`");
            }
            return Ok(Ty::Array(Box::new(el), n.parse().unwrap()));
        }
        if is_fn(t) || t.name == "extern:" {
            let mut args = Vec::new();
            for a in &t.args {
                args.push(if self.nest > 0 { self.resolve_name(a, map)? } else { self.resolve(a, map)? });
            }
            if t.name == "extern:" {
                for (i, a) in args.iter().enumerate() {
                    if !(self.c_value(a) || i + 1 == args.len() && *a == Ty::Unit) {
                        return self.not_c(a, t.args[i].span);
                    }
                }
                return Ok(Ty::CFn(args));
            }
            return Ok(Ty::Fn(t.name.clone(), args));
        }
        let Some(d) = self.adts.get(&t.name).cloned() else {
            if self.pacts.contains_key(&t.name) {
                return err_help(t.span, format!("`{}` is a pact, not a type", t.name), format!("use a type parameter, for example: <T: {}>", t.name));
            }
            return unknown(t.span, "type", &t.name, self.adts.keys());
        };
        if d.layout == Layout::Opaque {
            return err_help(t.span, format!("only C knows what is inside `{}`, so it needs a pointer", t.name), format!("use `Ptr<{0}>` or `MutPtr<{0}>`", t.name));
        }
        arity(d.generics.len())?;
        let mut args = Vec::new();
        for a in &t.args {
            args.push(self.resolve(a, map)?);
        }
        let ty = Ty::Adt(t.name.clone(), args);
        self.adt_at(&ty, t.span)?;
        Ok(ty)
    }

    /// Whether C can take and return `t` by value.
    fn c_value(&self, t: &Ty) -> bool {
        match t {
            Ty::Int(_) | Ty::Float | Ty::F32 | Ty::Bool | Ty::Ptr(_) | Ty::MutPtr(_) | Ty::CFn(_) => true,
            Ty::Adt(n, _) => self.adts.get(n).is_some_and(|d| d.layout == Layout::C),
            // A generic function is checked again for each real type.
            Ty::Param(_) => true,
            _ => false,
        }
    }
    fn not_c<X>(&self, t: &Ty, span: Span) -> Res<X> {
        let help = match t {
            Ty::Str => "pass `c_text(text)` through a `Ptr<U8>`; see lib/ffi.vow".to_string(),
            Ty::List(e) => format!("pass a `Ptr<{e}>` made with `data`; see lib/ffi.vow"),
            Ty::Array(e, _) => format!("C passes arrays as a pointer: `Ptr<{e}>`"),
            Ty::Adt(n, _) if self.adts.get(n).is_some_and(|d| !d.is_enum) => format!("declare it as `extern record {n}`, or pass a pointer to it"),
            Ty::Fn(..) => "use a C function pointer: `extern vow(...)`".into(),
            _ => "use numbers, `Bool`, `Ptr`, `MutPtr`, `extern vow(...)` or an `extern record`".into(),
        };
        err_help(span, format!("C has no type like `{t}`"), help)
    }
    fn need_unsafe(&self, what: &str, span: Span) -> Res<()> {
        if self.danger > 0 {
            return Ok(());
        }
        err_help(span, format!("{what} is unsafe, because the compiler cannot check it"), "make sure it is right, then wrap it in `unsafe { ... }`")
    }
    /// The C function pointer of a Vow or C function.
    fn fn_pointer(&mut self, n: &str, want: &Ty, span: Span) -> Res<(T, Ty)> {
        let all = self.fns[n].clone();
        let d = &all[0];
        if all.len() > 1 || !d.generics.is_empty() || d.kind == FnKind::Builtin || d.variadic {
            return err_help(span, format!("`{n}` has no single address"), "write a function of its own for C to call");
        }
        let none = HashMap::new();
        let mut tys = Vec::new();
        for p in &d.params {
            let t = self.resolve(&p.ty, &none)?;
            if p.mode == Mode::Mut || !self.c_value(&t) {
                return if p.mode == Mode::Mut { err_help(p.span, "C cannot pass an argument as `edit`", "take a `MutPtr` instead") } else { self.not_c(&t, p.span) };
            }
            tys.push(t);
        }
        tys.push(match &d.ret {
            Some(t) => self.resolve(t, &none)?,
            None => Ty::Unit,
        });
        let ty = Ty::CFn(tys);
        if ty != *want {
            return self.mismatch(span, want, &ty);
        }
        for e in &d.effects {
            self.need_effect(e, n, span)?;
        }
        let id = self.instance(d, vec![], span)?;
        Ok((T::FnPtr(id), ty))
    }

    fn adt_at(&mut self, ty: &Ty, span: Span) -> Res<Rc<Adt>> {
        match self.info.get(ty) {
            Some(Some(a)) => return Ok(a.clone()),
            Some(None) => {
                return err_help(span, format!("`{ty}` contains itself, so it would have infinite size"), "wrap the recursive part in `Box<...>`")
            }
            None => {}
        }
        if ty.depth() > 32 {
            return err(span, "this generic type expands forever");
        }
        self.info.insert(ty.clone(), None);
        self.nest += 1;
        let r = self.layout(ty);
        self.nest -= 1;
        match r {
            Ok(a) => self.info.insert(ty.clone(), Some(a)),
            Err(e) => {
                self.info.remove(ty);
                return Err(e);
            }
        };
        while self.nest == 0 {
            let Some(t) = self.pending.pop() else { break };
            self.adt_at(&t, span)?;
        }
        Ok(self.info[ty].clone().unwrap())
    }
    fn layout(&mut self, ty: &Ty) -> Res<Rc<Adt>> {
        let Ty::Adt(n, args) = ty else { unreachable!() };
        let d = self.adts[n].clone();
        let map: HashMap<_, _> = d.generics.iter().cloned().zip(args.iter().cloned()).collect();
        let mut variants = Vec::new();
        for (v, fs) in &d.variants {
            let mut out = Vec::new();
            for (f, t) in fs {
                let ty = self.resolve(t, &map)?;
                let mut el = &ty;
                while let Ty::Array(e, _) = el {
                    el = e;
                }
                if d.layout == Layout::C && !self.c_value(el) {
                    return self.not_c(el, t.span);
                }
                out.push((f.clone(), ty));
            }
            variants.push((v.clone(), out));
        }
        let copy = variants.iter().all(|(_, fs)| fs.iter().all(|(_, t)| self.is_copy(t)));
        Ok(Rc::new(Adt { is_enum: d.is_enum, variants, copy }))
    }
    /// Like `resolve`, but leaves the layout of user types for later.
    fn resolve_name(&mut self, t: &TypeExpr, map: &HashMap<String, Ty>) -> Res<Ty> {
        match self.adts.get(&t.name).cloned() {
            Some(d) if !map.contains_key(&t.name) && d.generics.len() == t.args.len() => {
                let mut args = Vec::new();
                for a in &t.args {
                    args.push(self.resolve_name(a, map)?);
                }
                let ty = Ty::Adt(t.name.clone(), args);
                self.pending.push(ty.clone());
                Ok(ty)
            }
            _ => self.resolve(t, map),
        }
    }
    /// Layout of an ADT that has already been validated.
    pub fn adt(&mut self, ty: &Ty) -> Rc<Adt> {
        self.adt_at(ty, Span::default()).expect("type was validated")
    }
    pub fn is_copy(&mut self, t: &Ty) -> bool {
        match t {
            Ty::Handle(_) | Ty::Str | Ty::List(_) | Ty::Box(_) | Ty::Task(_) | Ty::Channel(_) | Ty::Fn(..) | Ty::Param(_) => false,
            Ty::Adt(..) => self.adt(t).copy,
            _ => true,
        }
    }

    /// Matches a declared type against a concrete one, binding type parameters.
    fn unify(&self, t: &TypeExpr, ty: &Ty, gens: &[String], map: &mut HashMap<String, Ty>) -> bool {
        if gens.contains(&t.name) {
            return match map.get(&t.name) {
                Some(old) => old == ty,
                None => {
                    map.insert(t.name.clone(), ty.clone());
                    true
                }
            };
        }
        let (n, args) = ty.head();
        let same = n == t.name || (t.name == "I64" && n == "Int");
        same && args.len() == t.args.len() && t.args.iter().zip(args).all(|(a, b)| self.unify(a, b, gens, map))
    }

    // ---- functions ----

    fn instance(&mut self, d: &Rc<FnDecl>, targs: Vec<Ty>, span: Span) -> Res<usize> {
        if self.general {
            return Ok(0);
        }
        if let Some(i) = self.inst_ids.get(&(d.id, targs.clone())) {
            return Ok(*i);
        }
        if targs.iter().any(|t| t.depth() > 24) || self.insts.len() > 50_000 {
            return err(span, format!("`{}` needs endlessly many generic versions of itself", d.name));
        }
        let i = self.insts.len();
        self.inst_ids.insert((d.id, targs.clone()), i);
        self.insts.push((d.clone(), targs, span));
        Ok(i)
    }
    /// Every generic function with a body, or that a pact requires.
    pub fn generic_fns(&self) -> Vec<Rc<FnDecl>> {
        let mut all: Vec<_> = self.fns.values().flatten().filter(|f| !f.generics.is_empty() && f.kind != FnKind::Builtin).cloned().collect();
        all.sort_by_key(|f| f.id);
        all
    }
    /// Queues every non-generic function from user files, returning `main`.
    pub fn roots(&mut self, is_user: impl Fn(usize) -> bool) -> Res<Option<usize>> {
        let mut all: Vec<_> = self.fns.values().flatten().filter(|f| is_user(f.span.file) && f.generics.is_empty() && f.kind == FnKind::Normal).cloned().collect();
        all.sort_by_key(|f| f.id);
        let mut main = None;
        for f in all {
            let i = self.instance(&f, vec![], f.span)?;
            if f.name == "main" {
                if !f.params.is_empty() {
                    return err_help(f.span, "`main` takes no parameters", "use `args()` to read the command line");
                }
                main = Some(i);
            }
        }
        Ok(main)
    }

    fn add_local(&mut self, name: &str, ty: Ty, mutable: bool, kind: LK) -> usize {
        let i = self.locals.len();
        self.locals.push(Local { name: name.into(), ty, mutable, kind });
        self.scopes.last_mut().unwrap().insert(name.into(), i);
        i
    }

    pub fn check_fn(&mut self, i: usize) -> Res<TFn> {
        let (d, targs, _) = self.insts[i].clone();
        self.check_decl(d, targs, i)
    }
    pub fn check_decl(&mut self, d: Rc<FnDecl>, targs: Vec<Ty>, i: usize) -> Res<TFn> {
        self.bounds = d.bounds.clone();
        self.frames = vec![];
        self.loans = vec![];
        self.lending = Lend(Mode::Own);
        self.ret_known = true;
        self.subst = d.generics.iter().cloned().zip(targs.iter().cloned()).collect();
        self.locals = vec![];
        self.scopes = vec![HashMap::new()];
        self.loops = vec![];
        self.parallel = 0;
        self.danger = 0;
        self.fname = d.name.clone();
        if let Some(t) = &d.self_ty {
            let map = self.subst.clone();
            let t = self.resolve(t, &map)?;
            self.subst.insert("Self".into(), t);
        }
        let map = self.subst.clone();
        let ret = match &d.ret {
            Some(t) => self.resolve(t, &map)?,
            None => Ty::Unit,
        };
        self.ret = Ty0(ret.clone());
        let mut params = Vec::new();
        for p in &d.params {
            if self.scopes[0].contains_key(&p.name) {
                return err(p.span, format!("parameter `{}` appears twice", p.name));
            }
            let ty = self.resolve(&p.ty, &map)?;
            if d.kind == FnKind::Extern && p.mode == Mode::Mut {
                return err_help(p.span, "C cannot take an argument as `edit`", "take a `MutPtr`, and pass `pointer_to(edit x)`");
            }
            if d.kind == FnKind::Extern && !self.c_value(&ty) {
                return self.not_c(&ty, p.span);
            }
            let kind = match p.mode {
                Mode::Mut => LK::RefMut,
                Mode::Borrow if !self.is_copy(&ty) => LK::Ref,
                _ => LK::Owned,
            };
            let l = self.add_local(&p.name, ty, false, kind);
            if p.mode == Mode::Mut && is_fn(&p.ty) {
                self.loans.push(l);
            }
            params.push(l);
        }
        if d.kind == FnKind::Extern && ret != Ty::Unit && !self.c_value(&ret) {
            return self.not_c(&ret, d.span);
        }
        self.effects = vec![];
        self.contract = true;
        let mut requires = Vec::new();
        for e in &d.requires {
            requires.push(self.check_as(e, &Ty::Bool)?);
        }
        let rk = if self.is_copy(&ret) { LK::Owned } else { LK::Ref };
        self.scopes.push(HashMap::new());
        let result = self.add_local("result", ret.clone(), false, rk);
        let mut ensures = Vec::new();
        for e in &d.ensures {
            ensures.push(self.check_as(e, &Ty::Bool)?);
        }
        self.scopes.pop();
        self.contract = false;
        self.effects = d.effects.clone();
        let body = match &d.body {
            Some(b) => {
                let e = self.block(b, Some(&ret))?;
                if e.ty != ret && e.ty != Ty::Never {
                    let end = Span { start: b.span.end - 1, ..b.span };
                    return if e.ty == Ty::Unit {
                        err(end, format!("`{}` must return `{ret}`, but can reach the end without a value", d.name))
                    } else {
                        self.mismatch(e.span, &ret, &e.ty)
                    };
                }
                Some(e)
            }
            None => None,
        };
        let cname = if d.kind == FnKind::Extern { format!("c{i}_{}", d.name) } else { format!("v{i}_{}", d.name) };
        Ok(TFn { decl: d, cname, targs, params, locals: std::mem::take(&mut self.locals), ret, body, requires, ensures, result })
    }

    // ---- expressions ----

    fn mismatch<X>(&self, span: Span, want: &Ty, got: &Ty) -> Res<X> {
        let help = match (want, got) {
            (Ty::Int(_) | Ty::Float | Ty::F32, Ty::Int(_) | Ty::Float | Ty::F32) => Some(format!("convert it with `as {want}`")),
            (Ty::Ptr(a), Ty::MutPtr(b)) if a == b => Some(format!("convert it with `as {want}`")),
            (Ty::Str, _) => Some("turn a value into text with \"{value}\"".into()),
            (Ty::Adt(n, _), _) if n == "Option" => Some("wrap the value in `Some(...)`".into()),
            (_, Ty::Adt(n, _)) if n == "Option" || n == "Result" => Some("unwrap it with `when` or `?`".into()),
            (Ty::Box(_), _) => Some("wrap the value in `box(...)`".into()),
            _ => None,
        };
        Err(Diag { span, msg: format!("expected `{want}`, found `{got}`"), help })
    }
    fn check_as(&mut self, e: &Expr, ty: &Ty) -> Res<TExpr> {
        let t = self.check_or_never(e, ty)?;
        Ok(self.typed(t, ty))
    }
    /// Code generation needs a value of the right type even from `Never`.
    fn typed(&self, t: TExpr, ty: &Ty) -> TExpr {
        if t.ty == Ty::Never && *ty != Ty::Never {
            return TExpr { span: t.span, ty: ty.clone(), kind: T::Block(vec![], Some(Box::new(t))) };
        }
        t
    }
    /// Like `check_as`, for an argument passed as `mode`.
    fn check_passed(&mut self, e: &Expr, ty: &Ty, mode: Mode) -> Res<TExpr> {
        let Ty::Fn(sig, _) = ty else { return self.check_as(e, ty) };
        self.lending = Lend(mode);
        let mut t = self.check(e, Some(ty))?;
        self.settle(&mut t, sig, mode != Mode::Own)?;
        if t.ty != *ty && t.ty != Ty::Never {
            return self.mismatch(e.span, ty, &t.ty);
        }
        Ok(self.typed(t, ty))
    }
    /// Lets a function stand in for one that may do more. A function that is
    /// only lent runs during the call, so the caller answers for its effects.
    fn settle(&mut self, t: &mut TExpr, sig: &str, lent: bool) -> Res<()> {
        let Ty::Fn(have, args) = &t.ty else { return Ok(()) };
        if have == sig || modes(have) != modes(sig) {
            return Ok(());
        }
        let args = args.clone();
        let extra: Vec<_> = effects(have).into_iter().filter(|e| !effects(sig).contains(e)).collect();
        if !lent && !extra.is_empty() {
            return Ok(());
        }
        for e in extra {
            self.need_effect(&e, "this function value", t.span)?;
        }
        t.ty = Ty::Fn(sig.into(), args);
        Ok(())
    }
    /// Like `check_as`, but keeps the type `Never` visible to the caller.
    fn check_or_never(&mut self, e: &Expr, ty: &Ty) -> Res<TExpr> {
        let mut t = self.check(e, Some(ty))?;
        if let Ty::Fn(sig, _) = ty {
            self.settle(&mut t, sig, false)?;
        }
        if t.ty != *ty && t.ty != Ty::Never {
            return self.mismatch(e.span, ty, &t.ty);
        }
        Ok(t)
    }
    /// An expression whose value is discarded.
    fn effect_expr(&mut self, e: &Expr) -> Res<TExpr> {
        let want = matches!(e.kind, Ex::If(..) | Ex::Match(..) | Ex::Block(_) | Ex::Unsafe(_)).then_some(Ty::Unit);
        let t = self.check(e, want.as_ref())?;
        if matches!(&t.ty, Ty::Adt(n, _) if n == "Result") {
            return err_help(e.span, "this `Result` is ignored, so a failure would go unnoticed", "handle it with `when`, or pass the error on with `?`");
        }
        Ok(t)
    }
    /// The value of a block or match arm.
    fn tail(&mut self, e: &Expr, want: Option<&Ty>) -> Res<TExpr> {
        if want != Some(&Ty::Unit) {
            return match want {
                Some(w) => self.check_or_never(e, w),
                None => self.check(e, None),
            };
        }
        let t = self.effect_expr(e)?;
        if t.ty == Ty::Unit || t.ty == Ty::Never {
            return Ok(t);
        }
        Ok(TExpr { span: t.span, ty: Ty::Unit, kind: T::Block(vec![TStmt::Expr(t)], None) })
    }
    fn block(&mut self, b: &Block, want: Option<&Ty>) -> Res<TExpr> {
        self.scopes.push(HashMap::new());
        let r = self.block_inner(b, want);
        self.scopes.pop();
        r
    }
    fn block_inner(&mut self, b: &Block, want: Option<&Ty>) -> Res<TExpr> {
        let mut out = Vec::new();
        let mut never = false;
        let n = b.stmts.len();
        for (i, s) in b.stmts.iter().enumerate() {
            if never {
                return err(s.span, "this code can never run");
            }
            if let (true, true, St::Expr(e)) = (i + 1 == n, b.tail, &s.kind) {
                let t = self.tail(e, want)?;
                return Ok(TExpr { ty: t.ty.clone(), span: b.span, kind: T::Block(out, Some(Box::new(t))) });
            }
            let (st, nv) = self.stmt(s)?;
            never |= nv;
            out.push(st);
        }
        Ok(TExpr { ty: if never { Ty::Never } else { Ty::Unit }, span: b.span, kind: T::Block(out, None) })
    }

    fn loop_body(&mut self, b: &Block, par: bool) -> Res<(TExpr, bool)> {
        self.loops.push(false);
        let old = self.parallel;
        if par {
            self.parallel = self.loops.len();
        }
        let r = self.block(b, Some(&Ty::Unit));
        self.parallel = old;
        let broke = self.loops.pop().unwrap();
        Ok((r?, broke))
    }

    fn stmt(&mut self, s: &Stmt) -> Res<(TStmt, bool)> {
        Ok(match &s.kind {
            St::Let { name, mutable, ty, init } => {
                let map = self.subst.clone();
                let e = match ty {
                    Some(t) => {
                        let t = self.resolve(t, &map)?;
                        self.check_as(init, &t)?
                    }
                    None => self.check(init, None)?,
                };
                if e.ty == Ty::Never {
                    return err(init.span, "this never produces a value");
                }
                let l = self.add_local(name, e.ty.clone(), *mutable, LK::Owned);
                (TStmt::Let(l, e), false)
            }
            St::Assign(p, op, v) => {
                if self.contract {
                    return err(p.span, "a contract cannot change anything");
                }
                let p = self.check(p, None)?;
                if !is_place(&p) {
                    return err(p.span, "this cannot be assigned to");
                }
                let v = self.check_as(v, &p.ty)?;
                if let Some(op) = op {
                    self.arith_ok(*op, &p.ty, s.span)?;
                }
                (TStmt::Assign(p, *op, v, s.span), false)
            }
            St::While(c, b) => {
                let c = self.check_as(c, &Ty::Bool)?;
                let forever = matches!(c.kind, T::Bool(true));
                let (b, broke) = self.loop_body(b, false)?;
                (TStmt::While(c, b), forever && !broke)
            }
            St::ForRange(n, a, b, body, par) => {
                if *par {
                    self.need_effect("Thread", "parallel", s.span)?;
                }
                let (a, b) = self.pair(a, b)?;
                if !matches!(a.ty, Ty::Int(_)) {
                    return err(a.span, format!("a range needs integers, found `{}`", a.ty));
                }
                self.scopes.push(HashMap::new());
                let l = self.add_local(n, a.ty.clone(), false, LK::Owned);
                let r = self.loop_body(body, *par);
                self.scopes.pop();
                (TStmt::Range(l, a, b, r?.0, *par), false)
            }
            St::ForEach(ix, n, mode, xs, body, par) => {
                if *par {
                    self.need_effect("Thread", "parallel", s.span)?;
                }
                if *mode == Mode::Own {
                    return err_help(xs.span, "`for ... in take` is not supported yet", "take elements with `while` and `pop`");
                }
                let xs = self.check(xs, None)?;
                let Ty::List(el) = xs.ty.clone() else {
                    return err_help(xs.span, format!("cannot loop over `{}`", xs.ty), "loop over a list, or a range such as `0..10`");
                };
                if *mode == Mode::Mut && !is_place(&xs) {
                    return err(xs.span, "`edit` needs a variable, not a temporary value");
                }
                let kind = match mode {
                    Mode::Mut => LK::RefMut,
                    _ if self.is_copy(&el) => LK::Owned,
                    _ => LK::Ref,
                };
                self.scopes.push(HashMap::new());
                let ix = ix.as_ref().map(|i| self.add_local(i, Ty::Int(I64), false, LK::Owned));
                let l = self.add_local(n, *el, false, kind);
                let r = self.loop_body(body, *par);
                self.scopes.pop();
                (TStmt::Each(ix, l, *mode, xs, r?.0, *par), false)
            }
            St::Expr(e) => {
                let e = self.effect_expr(e)?;
                let never = e.ty == Ty::Never;
                (TStmt::Expr(e), never)
            }
        })
    }

    /// Checks two operands of the same type, letting a literal adapt.
    fn pair(&mut self, a: &Expr, b: &Expr) -> Res<(TExpr, TExpr)> {
        fn literal(e: &Expr) -> bool {
            match &e.kind {
                Ex::Int(_) | Ex::Float(_) | Ex::List(_) => true,
                Ex::Name(n) => n == "None",
                Ex::Neg(e) => literal(e),
                Ex::Bin(_, a, b) => literal(a) && literal(b),
                _ => false,
            }
        }
        if literal(a) && !literal(b) {
            let r = self.check(b, None)?;
            let l = self.check_as(a, &r.ty)?;
            return Ok((l, r));
        }
        let l = self.check(a, None)?;
        let r = self.check_as(b, &l.ty)?;
        Ok((l, r))
    }

    fn arith_ok(&self, op: Op, t: &Ty, span: Span) -> Res<()> {
        let int = matches!(t, Ty::Int(_));
        let ok = match op {
            Op::Add => int || t.is_float() || *t == Ty::Str,
            Op::Sub | Op::Mul | Op::Div => int || t.is_float(),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => int || t.is_float() || *t == Ty::Str,
            _ => int,
        };
        if ok {
            Ok(())
        } else {
            err(span, format!("this operator does not work on `{t}`"))
        }
    }

    fn bin(&mut self, op: Op, a: &Expr, b: &Expr, want: Option<&Ty>, span: Span) -> Res<(T, Ty)> {
        let (l, r, ty);
        match op {
            Op::And | Op::Or => {
                l = self.check_as(a, &Ty::Bool)?;
                r = self.check_as(b, &Ty::Bool)?;
                ty = Ty::Bool;
            }
            Op::Shl | Op::Shr => {
                l = self.check(a, want)?;
                r = self.check(b, None)?;
                self.arith_ok(op, &l.ty, a.span)?;
                self.arith_ok(op, &r.ty, b.span)?;
                ty = l.ty.clone();
            }
            Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                (l, r) = self.pair(a, b)?;
                if !matches!(op, Op::Eq | Op::Ne) && !matches!(l.ty, Ty::Int(_) | Ty::Float | Ty::F32 | Ty::Str) {
                    return self.compare(op, l, r, span);
                }
                ty = Ty::Bool;
            }
            _ => {
                match want {
                    Some(w @ (Ty::Int(_) | Ty::Float | Ty::F32)) => {
                        let x = self.check(a, Some(w))?;
                        if x.ty == *w {
                            r = self.check_as(b, w)?;
                            l = x;
                        } else {
                            (l, r) = self.pair(a, b)?;
                        }
                    }
                    _ => (l, r) = self.pair(a, b)?,
                }
                self.arith_ok(op, &l.ty, span)?;
                ty = l.ty.clone();
            }
        }
        Ok((T::Bin(op, Box::new(l), Box::new(r)), ty))
    }

    /// `a < b` on other types means `compare(a, b) < 0`.
    fn compare(&mut self, op: Op, l: TExpr, r: TExpr, span: Span) -> Res<(T, Ty)> {
        if !self.keeps(&l.ty, "Ordered") {
            return err_help(span, format!("this operator does not work on `{}`", l.ty), self.keep_help(&l.ty, "Ordered"));
        }
        let fits = self.overloads("compare", &l.ty);
        let d = fits[0].clone();
        let mut map = HashMap::new();
        self.unify(&d.params[0].ty, &l.ty, &d.generics, &mut map);
        let targs = d.generics.iter().map(|g| map[g].clone()).collect();
        let id = self.instance(&d, targs, span)?;
        let m = if self.is_copy(&l.ty) { Mode::Own } else { Mode::Borrow };
        let int = Ty::Int(I64);
        let call = TExpr { kind: T::Call(id, vec![(m, l), (m, r)]), ty: int.clone(), span };
        Ok((T::Bin(op, Box::new(call), Box::new(TExpr { kind: T::Int(0), ty: int, span })), Ty::Bool))
    }
    /// Versions of `name` that accept a first argument of type `t`, best first.
    fn overloads(&self, name: &str, t: &Ty) -> Vec<Rc<FnDecl>> {
        let mut fits: Vec<_> = self.fns[name].iter().filter(|c| c.params.first().is_some_and(|p| self.unify(&p.ty, t, &c.generics, &mut HashMap::new()))).cloned().collect();
        fits.sort_by_key(|c| c.generics.contains(&c.params[0].ty.name));
        fits
    }

    /// Uses a local, noting which closures capture it.
    fn local(&mut self, l: usize) -> (T, Ty) {
        for f in &mut self.frames {
            if l < f.first && !f.caps.contains(&l) {
                f.caps.push(l);
            }
        }
        (T::Local(l), self.locals[l].ty.clone())
    }

    fn lookup(&self, n: &str) -> Option<usize> {
        self.scopes.iter().rev().find_map(|s| s.get(n)).copied()
    }

    /// Finds variant `v`, using the expected type to settle ambiguity.
    fn find_variant(&self, v: &str, owner: Option<&str>, want: Option<&Ty>) -> Option<(String, usize)> {
        let c = self.variants.get(v)?;
        let want = match want {
            Some(Ty::Adt(n, _)) => Some(n.as_str()),
            _ => None,
        };
        let pick = |n: &str| c.iter().find(|(e, _)| e == n).cloned();
        match owner {
            Some(o) => pick(o),
            None => want.and_then(pick).or_else(|| if c.len() == 1 { Some(c[0].clone()) } else { None }),
        }
    }

    fn make(&mut self, name: &str, idx: usize, vals: Vec<(usize, &Expr)>, want: Option<&Ty>, span: Span) -> Res<(T, Ty)> {
        let d = self.adts[name].clone();
        let mut map = HashMap::new();
        if let Some(Ty::Adt(n, a)) = want {
            if n == name {
                map = d.generics.iter().cloned().zip(a.iter().cloned()).collect();
            }
        }
        let fields = &d.variants[idx].1;
        let mut out = Vec::new();
        for (i, e) in vals {
            let v = self.arg(e, &fields[i].1, &d.generics, &mut map, Mode::Own)?;
            out.push((i, v));
        }
        let mut args = Vec::new();
        for g in &d.generics {
            match map.get(g) {
                Some(t) => args.push(t.clone()),
                None => return err_help(span, format!("cannot tell what `{g}` is in `{name}` here"), "add a type, for example: let x: Option<Int> = None"),
            }
        }
        let ty = Ty::Adt(name.into(), args);
        self.adt_at(&ty, span)?;
        Ok((T::Make(idx, out), ty))
    }

    /// Checks an argument against a possibly generic declared type.
    fn arg(&mut self, e: &Expr, t: &TypeExpr, gens: &[String], map: &mut HashMap<String, Ty>, mode: Mode) -> Res<TExpr> {
        fn bound(t: &TypeExpr, gens: &[String], map: &HashMap<String, Ty>) -> bool {
            (!gens.contains(&t.name) || map.contains_key(&t.name)) && t.args.iter().all(|a| bound(a, gens, map))
        }
        if bound(t, gens, map) {
            let ty = self.resolve(t, map)?;
            return self.check_passed(e, &ty, mode);
        }
        let mut v = if is_fn(t) && (matches!(e.kind, Ex::Closure(..)) || self.is_fn_name(e)) {
            let mut known = Vec::new();
            for a in &t.args {
                known.push(if bound(a, gens, map) { Some(self.resolve(a, map)?) } else { None });
            }
            let (kind, ty) = self.closure(e, Some((t.name.clone(), known)), mode)?;
            TExpr { kind, ty, span: e.span }
        } else {
            if is_fn(t) {
                self.lending = Lend(mode);
            }
            self.check(e, None)?
        };
        self.fit(&mut v, t, gens, map, mode)?;
        Ok(v)
    }
    fn fit(&mut self, v: &mut TExpr, t: &TypeExpr, gens: &[String], map: &mut HashMap<String, Ty>, mode: Mode) -> Res<()> {
        if is_fn(t) {
            self.settle(v, &t.name, mode != Mode::Own)?;
        }
        if v.ty != Ty::Never && !self.unify(t, &v.ty, gens, map) {
            let mut m = map.clone();
            for g in gens {
                m.entry(g.clone()).or_insert(Ty::Adt(g.clone(), vec![]));
            }
            fn show(t: &TypeExpr, m: &HashMap<String, Ty>) -> String {
                let n = m.get(&t.name).map_or(t.name.clone(), |t| t.to_string());
                type_text(&n, &t.args.iter().map(|a| show(a, m)).collect::<Vec<_>>())
            }
            return err(v.span, format!("expected `{}`, found `{}`", show(t, &m), v.ty));
        }
        Ok(())
    }

    fn call(&mut self, name: &str, recv: Option<&Expr>, args: &[Arg], want: Option<&Ty>, span: Span) -> Res<(T, Ty)> {
        let Some(cands) = self.fns.get(name).cloned() else {
            return unknown(span, "function", name, self.fns.keys());
        };
        let mut all: Vec<(Option<Mode>, &Expr)> = Vec::new();
        all.extend(recv.map(|r| (None, r)));
        all.extend(args.iter().map(|a| (Some(a.mode), &a.expr)));
        // Overloads are chosen by the type of the first argument.
        let mut first = None;
        let d = if cands.len() == 1 {
            cands[0].clone()
        } else {
            let Some((_, e)) = all.first() else {
                return err(span, format!("`{name}` needs an argument"));
            };
            let v = self.check(e, None)?;
            let fits = self.overloads(name, &v.ty);
            if let (Ty::Array(_, n), "len", 1) = (&v.ty, name, all.len()) {
                let n = TExpr { kind: T::Int(*n), ty: Ty::Int(I64), span };
                return Ok((T::Block(vec![TStmt::Expr(v)], Some(Box::new(n))), Ty::Int(I64)));
            }
            let Some(best) = fits.first() else {
                return err(span, format!("no version of `{name}` accepts `{}`", v.ty));
            };
            first = Some(v);
            best.clone()
        };
        if d.danger {
            self.need_unsafe(&format!("calling `{name}`"), span)?;
        }
        let rest = if d.variadic { all.split_off(d.params.len().min(all.len())) } else { vec![] };
        if d.params.len() != all.len() {
            return err(span, format!("`{name}` takes {} argument(s), found {}", d.params.len(), all.len()));
        }
        let mut map = HashMap::new();
        if let (Some(w), Some(r)) = (want, &d.ret) {
            let mut m = HashMap::new();
            if self.unify(r, w, &d.generics, &mut m) {
                map = m;
            }
        }
        // The receiver's type is a better source than the expected result.
        if let Some(v) = &first {
            let mut m = HashMap::new();
            self.unify(&d.params[0].ty, &v.ty, &d.generics, &mut m);
            map.extend(m);
        }
        let mut out = Vec::new();
        for (i, ((mark, e), p)) in all.into_iter().zip(&d.params).enumerate() {
            let v = match first.take() {
                Some(mut v) if i == 0 => {
                    self.fit(&mut v, &p.ty, &d.generics, &mut map, p.mode)?;
                    v
                }
                _ => self.arg(e, &p.ty, &d.generics, &mut map, p.mode)?,
            };
            if d.kind == FnKind::Builtin && (name == "data" || name == "pointer") && !is_place(&v) {
                return err_help(e.span, "this value is gone before the pointer can be used", "store it in a variable first, which then keeps it alive");
            }
            out.push(self.pass(name, p.mode, mark, v, e.span)?);
        }
        for (_, e) in rest {
            let v = self.check(e, None)?;
            if !self.c_value(&v.ty) || matches!(v.ty, Ty::Adt(..)) {
                return self.not_c(&v.ty, e.span);
            }
            out.push((Mode::Own, v));
        }
        let mut targs = Vec::new();
        for g in &d.generics {
            match map.get(g) {
                Some(t) => targs.push(t.clone()),
                None => return err_help(span, format!("cannot tell what type `{g}` should be here"), "add a type to the variable, for example: let xs: List<Int> = ..."),
            }
        }
        for b in &d.bounds {
            if !self.keeps(&map[&b.param], &b.pact) {
                let t = &map[&b.param];
                return err_help(span, format!("`{name}` needs a type that keeps `{}`, and `{t}` does not", b.pact), self.keep_help(t, &b.pact));
            }
        }
        for e in &d.effects {
            self.need_effect(e, name, span)?;
        }
        let ret = match &d.ret {
            Some(t) => self.resolve(t, &map)?,
            None => Ty::Unit,
        };
        if d.kind == FnKind::Builtin && name == "clone" && self.has_task(&targs[0], &mut vec![]) {
            return err_help(span, format!("cannot clone `{}`, because a task or function value has only one owner", targs[0]), "share the data it needs instead, or make another one");
        }
        if d.kind == FnKind::Builtin && name == "as_function" && !matches!(targs[0], Ty::CFn(_) | Ty::Ptr(_) | Ty::MutPtr(_) | Ty::Param(_)) {
            return err_help(span, format!("a library cannot hold a `{}`", targs[0]), "say what you are looking for, for example: Symbol<extern vow(I32) -> I32>");
        }
        let id = self.instance(&d, targs, span)?;
        Ok((T::Call(id, out), ret))
    }
    /// Checks how an argument is passed.
    fn pass(&mut self, name: &str, mode: Mode, mark: Option<Mode>, v: TExpr, span: Span) -> Res<(Mode, TExpr)> {
            match (mode, mark) {
                (Mode::Mut, Some(Mode::Borrow | Mode::Own)) => {
                    return err_help(span, format!("`{name}` changes this argument"), "write `edit` before it to show that at the call");
                }
                (Mode::Borrow | Mode::Own, Some(Mode::Mut)) => {
                    return err_help(span, format!("`{name}` does not change this argument"), "remove `edit`");
                }
                _ => {}
            }
            if mode == Mode::Mut && !is_place(&v) && !matches!(&v.kind, T::Closure(c) if c.mode == Mode::Mut) {
                return err_help(span, "`edit` needs a variable, not a temporary value", "store it in a `var` first");
            }
            if mode == Mode::Mut && self.contract {
                return err(span, "a contract cannot change anything");
            }
            let mode = if mode == Mode::Borrow && self.is_copy(&v.ty) { Mode::Own } else { mode };
            Ok((mode, v))
    }
    /// Calls a function value.
    fn apply(&mut self, f: TExpr, name: &str, args: &[Arg], span: Span) -> Res<(T, Ty)> {
        if let Ty::CFn(tys) = f.ty.clone() {
            self.need_unsafe(&format!("calling `{name}`"), span)?;
            let (ret, ps) = tys.split_last().unwrap();
            if ps.len() != args.len() {
                return err(span, format!("`{name}` takes {} argument(s), found {}", ps.len(), args.len()));
            }
            let mut out = Vec::new();
            for (a, t) in args.iter().zip(ps) {
                if a.mode == Mode::Mut {
                    return err_help(a.expr.span, "C cannot take an argument as `edit`", "pass `pointer_to(edit x)`");
                }
                out.push(self.check_as(&a.expr, t)?);
            }
            return Ok((T::CallPtr(Box::new(f), out), ret.clone()));
        }
        let Ty::Fn(sig, tys) = f.ty.clone() else {
            return err(f.span, format!("this is `{}`, not a function", f.ty));
        };
        let ms = modes(&sig);
        if ms.len() != args.len() {
            return err(span, format!("`{name}` takes {} argument(s), found {}", ms.len(), args.len()));
        }
        // Only a borrowed function can have been lent as `edit`.
        let m = if matches!(f.kind, T::Local(l) if self.locals[l].kind == LK::RefMut) { Mode::Mut } else { Mode::Borrow };
        let mut out = vec![(m, f)];
        for ((a, m), t) in args.iter().zip(ms).zip(&tys) {
            let v = self.check_passed(&a.expr, t, m)?;
            out.push(self.pass(name, m, Some(a.mode), v, a.expr.span)?);
        }
        for e in effects(&sig) {
            self.need_effect(&e, name, span)?;
        }
        Ok((T::Apply(out), tys[tys.len() - 1].clone()))
    }
    /// Whether `e` names a function rather than a variable.
    fn is_fn_name(&self, e: &Expr) -> bool {
        matches!(&e.kind, Ex::Name(n) if self.lookup(n).is_none() && !self.consts.contains_key(n) && !self.variants.contains_key(n) && self.fns.contains_key(n))
    }
    /// A function's name used as a value is short for a closure calling it.
    fn named_fn(&self, n: &str, hint: &Option<Hint>, span: Span) -> Res<(Vec<CParam>, Option<TypeExpr>, Box<Expr>)> {
        let mut ps = Vec::new();
        let mut ms = Vec::new();
        let mut ret = None;
        if let Some((sig, _)) = hint {
            ms = modes(sig);
            for i in 0..ms.len() {
                ps.push(CParam { name: format!("a{i}"), ty: None, span });
            }
        } else {
            let all = &self.fns[n];
            if all.len() > 1 || !all[0].generics.is_empty() {
                return err_help(span, format!("cannot tell which version of `{n}` is meant"), format!("write a closure with a type, for example: |x: Int| {n}(x)"));
            }
            for (i, p) in all[0].params.iter().enumerate() {
                ms.push(p.mode);
                ps.push(CParam { name: format!("a{i}"), ty: Some((p.mode, p.ty.clone())), span });
            }
            ret = Some(all[0].ret.clone().unwrap_or(TypeExpr { name: "Unit".into(), args: vec![], span }));
        }
        let args = ps.iter().zip(ms).map(|(p, m)| Arg { mode: if m == Mode::Mut { m } else { Mode::Borrow }, expr: Expr { kind: Ex::Name(p.name.clone()), span } }).collect();
        Ok((ps, ret, Box::new(Expr { kind: Ex::Call(n.into(), args), span })))
    }
    fn closure(&mut self, e: &Expr, hint: Option<Hint>, mode: Mode) -> Res<(T, Ty)> {
        let span = e.span;
        let (ps, ret, body) = match &e.kind {
            Ex::Closure(ps, ret, body) => (ps.clone(), ret.clone(), body.clone()),
            Ex::Name(n) => self.named_fn(n, &hint, span)?,
            _ => unreachable!(),
        };
        let given = hint.as_ref().map(|h| modes(&h.0));
        if let Some(g) = &given {
            if g.len() != ps.len() {
                return err(span, format!("this function takes {} argument(s), but {} are needed here", ps.len(), g.len()));
            }
        }
        let map = self.subst.clone();
        let mut frame = Frame { first: self.locals.len(), owned: mode == Mode::Own, allowed: hint.as_ref().map(|h| effects(&h.0)), used: vec![], caps: vec![] };
        let first = frame.first;
        // Holds the place of a parameter, so that every closure has its own `first`.
        self.locals.push(Local { name: String::new(), ty: Ty::Unit, mutable: false, kind: LK::Owned });
        let (mut ms, mut tys, mut names) = (Vec::new(), Vec::new(), HashMap::new());
        let mut params = Vec::new();
        for (i, p) in ps.iter().enumerate() {
            let (m, ty) = match &p.ty {
                Some((m, t)) => (*m, self.resolve(t, &map)?),
                None => match hint.as_ref().and_then(|h| h.1[i].clone()) {
                    Some(t) => (given.as_ref().unwrap()[i], t),
                    None => return err_help(p.span, format!("cannot tell the type of `{}`", p.name), format!("write it, for example: |{}: Int|", p.name)),
                },
            };
            let kind = match m {
                Mode::Mut => LK::RefMut,
                Mode::Borrow if !self.is_copy(&ty) => LK::Ref,
                _ => LK::Owned,
            };
            let l = self.locals.len();
            if names.insert(p.name.clone(), l).is_some() {
                return err(p.span, format!("parameter `{}` appears twice", p.name));
            }
            if m == Mode::Mut && matches!(ty, Ty::Fn(..)) {
                self.loans.push(l);
            }
            self.locals.push(Local { name: p.name.clone(), ty: ty.clone(), mutable: false, kind });
            params.push(l);
            ms.push(m);
            tys.push(ty);
        }
        let want = match &ret {
            Some(t) => Some(self.resolve(t, &map)?),
            None => hint.as_ref().and_then(|h| h.1[ps.len()].clone()),
        };
        // A lent closure runs inside the call, so its effects are ours.
        if !frame.owned {
            frame.allowed = None;
        }
        self.scopes.push(names);
        self.frames.push(frame);
        let loops = std::mem::take(&mut self.loops);
        let parallel = std::mem::replace(&mut self.parallel, 0);
        let old_ret = std::mem::replace(&mut self.ret, Ty0(want.clone().unwrap_or(Ty::Unit)));
        let known = std::mem::replace(&mut self.ret_known, want.is_some());
        let body = self.tail(&body, want.as_ref());
        self.ret_known = known;
        self.ret = old_ret;
        self.parallel = parallel;
        self.loops = loops;
        self.scopes.pop();
        let frame = self.frames.pop().unwrap();
        let body = body?;
        let ret = match want {
            Some(t) => t,
            None if body.ty == Ty::Never => return err_help(span, "cannot tell what this function returns", "write it, for example: |x| -> Int { ... }"),
            None => body.ty.clone(),
        };
        let es = match (&hint, frame.owned) {
            (Some(h), _) => effects(&h.0),
            _ => crate::parser::sorted_effects(&frame.used),
        };
        tys.push(ret.clone());
        let c = Closure { mode, first, end: self.locals.len(), params, caps: frame.caps, ret, body };
        Ok((T::Closure(Box::new(c)), Ty::Fn(signature(&ms, &es), tys)))
    }

    fn need_effect(&mut self, e: &str, name: &str, span: Span) -> Res<()> {
        // A function value that is kept carries its effects in its type.
        if let Some(f) = self.frames.iter_mut().rev().find(|f| f.owned) {
            if f.allowed.as_ref().is_some_and(|a| !a.iter().any(|x| x == e)) {
                return err_help(span, format!("`{name}` uses {e}, but the type of this function value does not allow it"), format!("add `uses {e}` to that type"));
            }
            if !f.used.iter().any(|x| x == e) {
                f.used.push(e.into());
            }
            return Ok(());
        }
        if self.effects.iter().any(|x| x == e) {
            return Ok(());
        }
        if self.contract {
            return err(span, format!("a contract cannot use {e}, but `{name}` does"));
        }
        let mut l = self.effects.clone();
        l.push(e.into());
        err_help(span, format!("`{name}` uses {e}, but `{}` does not declare it", self.fname), format!("add `uses {}` to the signature of `{}`", l.join(", "), self.fname))
    }
    /// Whether cloning a `t` would have to clone a task or function.
    fn has_task(&mut self, t: &Ty, seen: &mut Vec<Ty>) -> bool {
        match t {
            Ty::Task(_) | Ty::Fn(..) => true,
            Ty::List(t) | Ty::Box(t) => self.has_task(t, seen),
            Ty::Adt(..) if !seen.contains(t) => {
                seen.push(t.clone());
                self.adt(t).variants.iter().any(|v| v.1.iter().any(|f| self.has_task(&f.1, seen)))
            }
            // Cloning a channel only makes another handle.
            _ => false,
        }
    }
    fn spawn(&mut self, x: &Expr, want: Option<&Ty>, span: Span) -> Res<(T, Ty)> {
        self.need_effect("Thread", "spawn", span)?;
        let inner = match want {
            Some(Ty::Task(t)) => Some((**t).clone()),
            _ => None,
        };
        let v = self.check(x, inner.as_ref())?;
        let (T::Call(id, mut args), Ex::Call(..) | Ex::Method(..)) = (v.kind, &x.kind) else {
            return err_help(x.span, "`spawn` needs a function call", "for example: let task = spawn work(data)");
        };
        if let Some(a) = args.iter().find(|a| a.0 == Mode::Mut) {
            return err_help(a.1.span, "a new thread cannot change a variable that belongs to this one", "give it the value and return the result, or use `for x in parallel edit`");
        }
        if v.ty == Ty::Never {
            return err(x.span, "this never returns, so there would be nothing to wait for");
        }
        // The thread may outlive this scope, so closures take what they use.
        for a in &mut args {
            if let T::Closure(c) = &mut a.1.kind {
                c.mode = Mode::Own;
            }
        }
        Ok((T::Spawn(id, args), Ty::Task(Box::new(v.ty))))
    }

    fn check(&mut self, e: &Expr, want: Option<&Ty>) -> Res<TExpr> {
        let span = e.span;
        let lending = std::mem::take(&mut self.lending).0;
        let (kind, ty) = match &e.kind {
            Ex::Int(v) => match want {
                Some(w) if w.is_float() => (T::Float(format!("{v}.0")), w.clone()),
                _ => self.int(*v, want, span)?,
            },
            Ex::Float(v) => (T::Float(v.clone()), if want == Some(&Ty::F32) { Ty::F32 } else { Ty::Float }),
            Ex::Byte(v) => (T::Int(*v as i128), Ty::Int(U8)),
            Ex::Bool(v) => (T::Bool(*v), Ty::Bool),
            Ex::Str(parts) => {
                if let [Part::Lit(b)] = parts.as_slice() {
                    (T::Str(b.clone()), Ty::Str)
                } else {
                    let mut out = Vec::new();
                    for p in parts {
                        out.push(match p {
                            Part::Lit(b) => TPart::Lit(b.clone()),
                            Part::Expr(e) => TPart::Expr(self.check(e, None)?),
                        });
                    }
                    (T::Interp(out), Ty::Str)
                }
            }
            Ex::Name(n) => {
                if let Some(l) = self.lookup(n) {
                    if lending != Mode::Mut && self.loans.contains(&l) {
                        return err_help(span, format!("`{n}` may change variables of the caller, so it can only be called or passed on"), format!("pass it as `edit {n}`"));
                    }
                    self.local(l)
                } else if let Some((t, e)) = self.consts.remove(n) {
                    // Removed while checking, so a constant cannot refer to itself.
                    let old = std::mem::replace(&mut self.scopes, vec![HashMap::new()]);
                    let frames = std::mem::take(&mut self.frames);
                    let r = self.resolve(&t, &HashMap::new()).and_then(|ty| self.check_as(&e, &ty));
                    self.scopes = old;
                    self.frames = frames;
                    self.consts.insert(n.clone(), (t, e));
                    let mut r = r?;
                    r.span = span;
                    return Ok(r);
                } else if let Some((a, i)) = self.find_variant(n, None, want) {
                    let k = self.adts[&a].variants[i].1.len();
                    if k > 0 {
                        return err(span, format!("`{n}` needs {k} value(s)"));
                    }
                    self.make(&a, i, vec![], want, span)?
                } else if self.variants.contains_key(n) {
                    return err_help(span, format!("several choices have a variant `{n}`"), format!("write it as `ChoiceName.{n}`"));
                } else if self.fns.contains_key(n) {
                    match want {
                        Some(w @ Ty::CFn(_)) => self.fn_pointer(n, w, span)?,
                        _ => self.closure(e, hint_of(want), lending)?,
                    }
                } else {
                    let names: Vec<String> = self.scopes.iter().flat_map(|s| s.keys().cloned()).chain(self.consts.keys().cloned()).collect();
                    return unknown(span, "name", n, names.iter());
                }
            }
            Ex::Neg(x) => {
                if let Ex::Int(v) = x.kind {
                    if let Some(w) = want.filter(|w| w.is_float()) {
                        (T::Float(format!("-{v}.0")), w.clone())
                    } else {
                        self.int(-v, want, span)?
                    }
                } else {
                    let v = self.check(x, want)?;
                    if !matches!(v.ty, Ty::Float | Ty::F32 | Ty::Int(IntK { signed: true, .. })) {
                        return err(span, format!("cannot negate `{}`", v.ty));
                    }
                    let ty = v.ty.clone();
                    (T::Neg(Box::new(v)), ty)
                }
            }
            Ex::Not(x) => (T::Not(Box::new(self.check_as(x, &Ty::Bool)?)), Ty::Bool),
            Ex::BitNot(x) => {
                let v = self.check(x, want)?;
                self.arith_ok(Op::BitAnd, &v.ty, span)?;
                let ty = v.ty.clone();
                (T::BitNot(Box::new(v)), ty)
            }
            Ex::Deref(x) => {
                let v = self.check(x, None)?;
                if let Some(t) = v.ty.raw().cloned() {
                    self.need_unsafe("following a pointer", span)?;
                    if t == Ty::Unit || matches!(&t, Ty::Adt(n, _) if self.adts[n].layout == Layout::Opaque) {
                        return err_help(span, format!("nothing is known about what this `{}` points to", v.ty), "convert it first, for example: *(p as Ptr<I32>)");
                    }
                    return Ok(TExpr { kind: T::Deref(Box::new(v)), ty: t, span });
                }
                let Ty::Box(t) = v.ty.clone() else {
                    return err(span, format!("`*` opens a `Box`, but this is `{}`", v.ty));
                };
                (T::Deref(Box::new(v)), *t)
            }
            Ex::Bin(op, a, b) => self.bin(*op, a, b, want, span)?,
            Ex::Closure(..) if matches!(want, Some(Ty::CFn(_))) => {
                return err_help(span, "C needs a function with a name here", "C cannot hold what a closure captures; pass data through a pointer argument");
            }
            Ex::Closure(..) => self.closure(e, hint_of(want), lending)?,
            Ex::Apply(f, args) => {
                let f = self.check(f, None)?;
                self.apply(f, "this function", args, span)?
            }
            Ex::Call(n, args) => {
                if let Some(l) = self.lookup(n).filter(|l| matches!(self.locals[*l].ty, Ty::Fn(..) | Ty::CFn(_)) || !self.fns.contains_key(n)) {
                    let (kind, ty) = self.local(l);
                    let (kind, ty) = self.apply(TExpr { kind, ty, span }, n, args, span)?;
                    return Ok(TExpr { kind, ty, span });
                }
                if self.variants.contains_key(n) || n.starts_with(|c: char| c.is_ascii_uppercase()) {
                    self.variant_call(n, None, args, want, span)?
                } else {
                    self.call(n, None, args, want, span)?
                }
            }
            Ex::Method(r, n, args) => match &r.kind {
                Ex::Name(o) if self.lookup(o).is_none() && self.adts.contains_key(o) => self.variant_call(n, Some(o), args, want, span)?,
                _ if !self.fns.contains_key(n) => {
                    let Ok(f) = self.check(&Expr { kind: Ex::Field(r.clone(), n.clone()), span }, None) else {
                        return unknown(span, "function", n, self.fns.keys());
                    };
                    self.apply(f, n, args, span)?
                }
                _ => self.call(n, Some(r), args, want, span)?,
            },
            Ex::Field(x, f) => {
                if let Ex::Name(o) = &x.kind {
                    if self.lookup(o).is_none() && self.adts.contains_key(o) {
                        let (k, ty) = self.variant_call(f, Some(o), &[], want, span)?;
                        return Ok(TExpr { kind: k, ty, span });
                    }
                }
                let v = self.check(x, None)?;
                let Ty::Adt(n, _) = &v.ty else {
                    return err(span, format!("`{}` has no fields", v.ty));
                };
                let a = self.adt_at(&v.ty, span)?;
                if a.is_enum {
                    return err_help(span, format!("`{n}` is a choice"), "look inside it with `when`");
                }
                let Some(i) = a.variants[0].1.iter().position(|(k, _)| k == f) else {
                    if self.fns.contains_key(f) {
                        return err_help(span, format!("`{n}` has no field `{f}`"), format!("to call the function, write `.{f}()`"));
                    }
                    return unknown(span, "field", f, a.variants[0].1.iter().map(|x| &x.0));
                };
                (T::Field(Box::new(v), i), a.variants[0].1[i].1.clone())
            }
            Ex::Index(x, i) => {
                let v = self.check(x, None)?;
                let ix = self.check_as(i, &Ty::Int(I64))?;
                match v.ty.clone() {
                    Ty::List(t) | Ty::Array(t, _) => (T::Index(Box::new(v), Box::new(ix)), *t),
                    Ty::Str => {
                        let d = self.fns["byte_at"][0].clone();
                        let id = self.instance(&d, vec![], span)?;
                        (T::Call(id, vec![(Mode::Borrow, v), (Mode::Own, ix)]), Ty::Int(U8))
                    }
                    t => return err(span, format!("cannot index into `{t}`")),
                }
            }
            Ex::Struct(n, fs) => {
                let Some(d) = self.adts.get(n).cloned() else {
                    return unknown(span, "type", n, self.adts.keys());
                };
                if d.is_enum {
                    return err(span, format!("`{n}` is a choice; use one of its variants"));
                }
                let decl = &d.variants[0].1;
                let mut vals: Vec<(usize, &Expr)> = Vec::new();
                for (f, e) in fs {
                    let Some(i) = decl.iter().position(|(k, _)| k == f) else {
                        return unknown(e.span, "field", f, decl.iter().map(|x| &x.0));
                    };
                    if vals.iter().any(|v| v.0 == i) {
                        return err(e.span, format!("field `{f}` is set twice"));
                    }
                    vals.push((i, e));
                }
                let missing: Vec<_> = (0..decl.len()).filter(|i| !vals.iter().any(|v| v.0 == *i)).map(|i| format!("`{}`", decl[i].0)).collect();
                if !missing.is_empty() {
                    return err(span, format!("missing field(s) {} in `{n}`", missing.join(", ")));
                }
                self.make(n, 0, vals, want, span)?
            }
            Ex::List(xs) => {
                let mut el = match want {
                    Some(Ty::Array(t, n)) if *n != xs.len() as i128 => return err(span, format!("`Array<{t}, {n}>` needs {n} value(s), found {}", xs.len())),
                    Some(Ty::List(t) | Ty::Array(t, _)) => Some((**t).clone()),
                    _ => None,
                };
                let mut out = Vec::new();
                for x in xs {
                    let v = match &el {
                        Some(t) => self.check_as(x, t)?,
                        None => self.check(x, None)?,
                    };
                    if el.is_none() && v.ty != Ty::Never {
                        el = Some(v.ty.clone());
                    }
                    out.push(v);
                }
                let Some(el) = el else {
                    return err_help(span, "cannot tell what this empty list holds", "add a type, for example: let xs: List<Int> = []");
                };
                if let Some(w @ Ty::Array(..)) = want {
                    return Ok(TExpr { kind: T::List(out), ty: w.clone(), span });
                }
                (T::List(out), Ty::List(Box::new(el)))
            }
            Ex::If(c, t, f) => {
                let c = self.check_as(c, &Ty::Bool)?;
                match f {
                    None => {
                        if want.is_some_and(|w| *w != Ty::Unit) {
                            return err(span, "this `if` needs an `else` to produce a value");
                        }
                        let t = self.block(t, Some(&Ty::Unit))?;
                        (T::If(Box::new(c), Box::new(t), None), Ty::Unit)
                    }
                    Some(f) => {
                        let t = self.block(t, want)?;
                        let w = want.cloned().or(if t.ty == Ty::Never { None } else { Some(t.ty.clone()) });
                        let f = self.tail(f, w.as_ref())?;
                        if t.ty != Ty::Never && f.ty != Ty::Never && t.ty != f.ty {
                            return self.mismatch(t.span, &f.ty, &t.ty);
                        }
                        let ty = if t.ty == Ty::Never { f.ty.clone() } else { t.ty.clone() };
                        (T::If(Box::new(c), Box::new(t), Some(Box::new(f))), ty)
                    }
                }
            }
            Ex::Match(mode, x, arms) => self.matching(*mode, x, arms, want, span)?,
            Ex::Block(b) => {
                let t = self.block(b, want)?;
                return Ok(t);
            }
            Ex::Unsafe(b) => {
                self.need_effect("Foreign", "unsafe", span)?;
                self.danger += 1;
                let t = self.block(b, want);
                self.danger -= 1;
                return t;
            }
            Ex::Cast(x, t, wrap) => {
                let map = self.subst.clone();
                let to = self.resolve(t, &map)?;
                let v = self.check(x, Some(&to).filter(|t| matches!(t, Ty::CFn(_))))?;
                let address = |t: &Ty| matches!(t, Ty::Ptr(_) | Ty::MutPtr(_) | Ty::CFn(_));
                let number = Ty::Int(IntK { signed: false, bits: 64 });
                let same = v.ty == to || matches!((&v.ty, &to), (Ty::MutPtr(a), Ty::Ptr(b)) if a == b);
                if !wrap && address(&to) && (address(&v.ty) || v.ty == number) && !same {
                    self.need_unsafe(&format!("converting `{}` to `{to}`", v.ty), span)?;
                }
                let ok = match (&v.ty, &to) {
                    (a, b) if address(b) => !wrap && (address(a) || *a == number),
                    (a, b) if address(a) => !wrap && *b == number,
                    (Ty::Int(_), Ty::Int(_)) => true,
                    (Ty::Int(_), t) | (t, Ty::Int(_)) if t.is_float() => !wrap,
                    (Ty::Bool, Ty::Int(_)) => !wrap,
                    (a, b) if a.is_float() && b.is_float() => !wrap,
                    _ => false,
                };
                if !ok {
                    return err(span, format!("cannot convert `{}` to `{to}` this way", v.ty));
                }
                (T::Cast(Box::new(v), *wrap), to)
            }
            Ex::Spawn(x) => self.spawn(x, want, span)?,
            Ex::Try(x) => {
                self.not_parallel("`?`", span)?;
                self.known_ret(span)?;
                let ret = self.ret.0.clone();
                // What is wanted from `f()?` says what is wanted from `f()`.
                let inner = match (want, &ret) {
                    (Some(w), Ty::Adt(n, a)) if (n == "Result" || n == "Option") && matches!(x.kind, Ex::Call(..) | Ex::Method(..)) => {
                        let mut a = a.clone();
                        a[0] = w.clone();
                        Some(Ty::Adt(n.clone(), a))
                    }
                    _ => None,
                };
                let v = self.check(x, inner.as_ref())?;
                match (&v.ty, &ret) {
                    (Ty::Adt(a, x), Ty::Adt(b, y)) if a == b && (a == "Option" || (a == "Result" && x[1] == y[1])) => {
                        let ty = x[0].clone();
                        (T::Try(Box::new(v)), ty)
                    }
                    (Ty::Adt(a, _), _) if a == "Option" || a == "Result" => {
                        return err(span, format!("`?` on `{}` cannot pass its failure on from a function returning `{ret}`", v.ty));
                    }
                    _ => return err(span, format!("`?` needs an `Option` or `Result`, found `{}`", v.ty)),
                }
            }
            Ex::Return(v) => {
                let ret = self.ret.0.clone();
                if self.contract {
                    return err(span, "a contract cannot return");
                }
                self.not_parallel("`return`", span)?;
                self.known_ret(span)?;
                let v = match v {
                    Some(v) => Some(Box::new(self.check_as(v, &ret)?)),
                    None if ret == Ty::Unit => None,
                    None => return err(span, format!("`{}` must return `{ret}`", self.fname)),
                };
                (T::Return(v), Ty::Never)
            }
            Ex::Break | Ex::Continue => {
                let br = matches!(e.kind, Ex::Break);
                if br && self.loops.len() == self.parallel {
                    self.not_parallel("`break`", span)?;
                }
                match self.loops.last_mut() {
                    Some(b) => *b |= br,
                    None => return err(span, "there is no loop here"),
                }
                (if br { T::Break } else { T::Continue }, Ty::Never)
            }
        };
        Ok(TExpr { kind, ty, span })
    }

    fn known_ret(&self, span: Span) -> Res<()> {
        if self.ret_known {
            return Ok(());
        }
        err_help(span, "cannot tell what this function returns", "write it, for example: |x| -> Int { ... }")
    }
    fn not_parallel(&self, what: &str, span: Span) -> Res<()> {
        if self.parallel == 0 {
            return Ok(());
        }
        err_help(span, format!("{what} cannot leave a parallel loop, because other iterations are still running"), "store the outcome in the item with `for x in parallel edit`, and look at it afterwards")
    }

    fn int(&self, v: i128, want: Option<&Ty>, span: Span) -> Res<(T, Ty)> {
        let k = match want {
            Some(Ty::Int(k)) => *k,
            _ => I64,
        };
        let (lo, hi) = k.range();
        if v < lo || v > hi {
            return err(span, format!("{v} does not fit in `{}`", Ty::Int(k)));
        }
        Ok((T::Int(v), Ty::Int(k)))
    }

    fn variant_call(&mut self, n: &str, owner: Option<&str>, args: &[Arg], want: Option<&Ty>, span: Span) -> Res<(T, Ty)> {
        let Some((a, i)) = self.find_variant(n, owner, want) else {
            if owner.is_none() && self.variants.get(n).is_some_and(|c| c.len() > 1) {
                return err_help(span, format!("several choices have a variant `{n}`"), format!("write it as `ChoiceName.{n}(...)`"));
            }
            return unknown(span, "variant", n, self.variants.keys());
        };
        let k = self.adts[&a].variants[i].1.len();
        if k != args.len() {
            return err(span, format!("`{n}` holds {k} value(s), found {}", args.len()));
        }
        self.make(&a, i, args.iter().map(|a| &a.expr).enumerate().collect(), want, span)
    }

    // ---- match ----

    fn matching(&mut self, mode: Mode, x: &Expr, arms: &[(Pat, Expr)], want: Option<&Ty>, span: Span) -> Res<(T, Ty)> {
        let v = self.check(x, None)?;
        if mode == Mode::Mut && !is_place(&v) {
            return err(v.span, "`edit` needs a variable, not a temporary value");
        }
        // Temporaries and copyable values are simply taken apart.
        let mode = if mode != Mode::Mut && (!is_place(&v) || self.is_copy(&v.ty)) { Mode::Own } else { mode };
        let mut out: Vec<(TPat, TExpr)> = Vec::new();
        let mut want = want.cloned();
        for (p, e) in arms {
            self.scopes.push(HashMap::new());
            let r = (|| -> Res<(TPat, TExpr)> {
                let p = self.pat(p, &v.ty, mode)?;
                Ok((p, self.tail(e, want.as_ref())?))
            })();
            self.scopes.pop();
            let (p, t) = r?;
            if want.is_none() && t.ty != Ty::Never {
                want = Some(t.ty.clone());
            }
            out.push((p, t));
        }
        let mut rows: Vec<Vec<&TPat>> = Vec::new();
        for ((p, _), (src, _)) in out.iter().zip(arms) {
            if self.useful(&rows, &[p], &[v.ty.clone()]).is_none() {
                return err(src.span, "this pattern can never match; earlier ones cover it");
            }
            rows.push(vec![p]);
        }
        if let Some(w) = self.useful(&rows, &[&TPat::Wild], &[v.ty.clone()]) {
            return err_help(span, format!("this `when` does not handle `{}`", w[0]), "add an arm for it, or `_ => ...` for everything else");
        }
        let ty = if out.iter().all(|a| a.1.ty == Ty::Never) { Ty::Never } else { want.unwrap() };
        Ok((T::Match(mode, Box::new(v), out), ty))
    }

    fn pat(&mut self, p: &Pat, ty: &Ty, mode: Mode) -> Res<TPat> {
        Ok(match (&p.kind, ty) {
            (Pk::Wild, _) => TPat::Wild,
            (Pk::Bind(n), _) => {
                if self.scopes.last().unwrap().contains_key(n) {
                    return err(p.span, format!("`{n}` is bound twice in this pattern"));
                }
                let kind = match mode {
                    Mode::Mut => LK::RefMut,
                    Mode::Borrow if !self.is_copy(ty) => LK::Ref,
                    _ => LK::Owned,
                };
                TPat::Bind(self.add_local(n, ty.clone(), false, kind))
            }
            (Pk::Int(v), Ty::Int(_)) => {
                self.int(*v, Some(ty), p.span)?;
                TPat::Int(*v)
            }
            (Pk::Bool(v), Ty::Bool) => TPat::Bool(*v),
            (Pk::Str(v), Ty::Str) => TPat::Str(v.clone()),
            (Pk::Variant(n, sub), Ty::Adt(en, _)) => {
                let a = self.adt_at(ty, p.span)?;
                let Some(i) = a.variants.iter().position(|v| v.0 == *n).filter(|_| a.is_enum) else {
                    return unknown(p.span, &format!("`{en}` variant"), n, a.variants.iter().map(|v| &v.0));
                };
                let fs = &a.variants[i].1;
                if fs.len() != sub.len() {
                    return err(p.span, format!("`{n}` holds {} value(s), but the pattern has {}", fs.len(), sub.len()));
                }
                let mut out = Vec::new();
                for (s, (_, t)) in sub.iter().zip(fs) {
                    out.push(self.pat(s, t, mode)?);
                }
                TPat::Variant(i, out, ty.clone())
            }
            _ => return err(p.span, format!("this pattern cannot match a value of type `{ty}`")),
        })
    }

    /// Finds a value matched by `q` but by none of `rows`, described as text.
    fn useful(&mut self, rows: &[Vec<&TPat>], q: &[&TPat], tys: &[Ty]) -> Option<Vec<String>> {
        let Some(head) = q.first() else {
            return if rows.is_empty() { Some(vec![]) } else { None };
        };
        #[derive(Clone, PartialEq)]
        enum C {
            V(usize),
            I(i128),
            B(bool),
            S(Vec<u8>),
        }
        fn ctor(p: &TPat) -> Option<C> {
            match p {
                TPat::Variant(i, ..) => Some(C::V(*i)),
                TPat::Int(v) => Some(C::I(*v)),
                TPat::Bool(b) => Some(C::B(*b)),
                TPat::Str(s) => Some(C::S(s.clone())),
                _ => None,
            }
        }
        let adt = match &tys[0] {
            Ty::Adt(..) => Some(self.adt(&tys[0])).filter(|a| a.is_enum),
            _ => None,
        };
        let all: Option<Vec<C>> = match (&tys[0], &adt) {
            (Ty::Bool, _) => Some(vec![C::B(true), C::B(false)]),
            (_, Some(a)) => Some((0..a.variants.len()).map(C::V).collect()),
            _ => None,
        };
        let seen: Vec<C> = rows.iter().filter_map(|r| ctor(r[0])).collect();
        let tries: Vec<C> = match (ctor(head), all) {
            (Some(c), _) => vec![c],
            (None, Some(all)) if all.iter().all(|c| seen.contains(c)) => all,
            (None, all) => {
                // Some constructor is missing: only wildcard rows matter.
                let rest: Vec<Vec<&TPat>> = rows.iter().filter(|r| ctor(r[0]).is_none()).map(|r| r[1..].to_vec()).collect();
                let mut w = self.useful(&rest, &q[1..], &tys[1..])?;
                let miss = all.and_then(|a| a.into_iter().find(|c| !seen.contains(c)));
                let name = match (miss, &adt) {
                    (Some(C::V(i)), Some(a)) if !seen.is_empty() || a.variants.len() == 1 => {
                        let k = a.variants[i].1.len();
                        format!("{}{}", a.variants[i].0, if k > 0 { format!("({})", vec!["_"; k].join(", ")) } else { String::new() })
                    }
                    (Some(C::B(b)), _) => b.to_string(),
                    _ => "_".into(),
                };
                w.insert(0, name);
                return Some(w);
            }
        };
        for c in tries {
            let subt: Vec<Ty> = match (&c, &adt) {
                (C::V(i), Some(a)) => a.variants[*i].1.iter().map(|f| f.1.clone()).collect(),
                _ => vec![],
            };
            let k = subt.len();
            let wild = TPat::Wild;
            let open = |r: &[&'_ TPat]| -> Option<Vec<*const TPat>> {
                let mut v: Vec<*const TPat> = match r[0] {
                    TPat::Variant(_, s, _) if ctor(r[0]).as_ref() == Some(&c) => s.iter().map(|p| p as *const _).collect(),
                    p if ctor(p).is_none() => vec![&wild as *const _; k],
                    p if ctor(p).as_ref() == Some(&c) => vec![],
                    _ => return None,
                };
                v.extend(r[1..].iter().map(|p| *p as *const _));
                Some(v)
            };
            // SAFETY: the pointers only live for this iteration, while `rows`,
            // `q` and `wild` are all still borrowed or in scope.
            let deref = |v: Vec<*const TPat>| -> Vec<&TPat> { v.into_iter().map(|p| unsafe { &*p }).collect() };
            let sub: Vec<Vec<&TPat>> = rows.iter().filter_map(|r| open(r)).map(deref).collect();
            let q2 = deref(open(q).unwrap());
            let mut t2 = subt;
            t2.extend_from_slice(&tys[1..]);
            if let Some(mut w) = self.useful(&sub, &q2, &t2) {
                let rest = w.split_off(k);
                let name = match (&c, &adt) {
                    (C::V(i), Some(a)) if k > 0 => format!("{}({})", a.variants[*i].0, w.join(", ")),
                    (C::V(i), Some(a)) => a.variants[*i].0.clone(),
                    (C::B(b), _) => b.to_string(),
                    _ => "_".into(),
                };
                let mut r = vec![name];
                r.extend(rest);
                return Some(r);
            }
        }
        None
    }
}
