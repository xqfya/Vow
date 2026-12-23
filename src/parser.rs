//! Tokens -> syntax tree. A newline ends a statement unless we are inside
//! parentheses or brackets, or the next line starts with `.`.

use crate::ast::*;
use crate::lexer::*;

pub const EFFECTS: &[&str] = &["Console", "File", "Clock", "Env", "Process", "Thread", "Network", "Window", "Foreign"];

const RESERVED: &[&str] = &[
    "vow", "record", "choice", "let", "var", "if", "else", "while", "for", "in", "when", "return", "break",
    "continue", "true", "false", "edit", "take", "uses", "expects", "promises", "import", "const", "extern", "pact", "keeps",
    "builtin", "as", "spawn", "parallel", "unsafe",
];

pub struct Parser<'a> {
    src: &'a str,
    toks: Vec<Token>,
    pos: usize,
    /// Newlines are insignificant (inside parentheses or brackets).
    free: bool,
    /// `Name {` is not a struct literal (inside conditions).
    no_struct: bool,
}

pub fn parse(src: &str, toks: Vec<Token>) -> Res<Vec<Item>> {
    let mut p = Parser { src, toks, pos: 0, free: false, no_struct: false };
    let mut items = Vec::new();
    while *p.peek() != Tok::Eof {
        items.push(p.item()?);
    }
    Ok(items)
}

/// `x += 1` where an expression belongs is short for a one-statement block.
fn as_expr(st: Stmt) -> Expr {
    match st {
        Stmt { kind: St::Expr(e), .. } => e,
        st => Expr { span: st.span, kind: Ex::Block(Block { span: st.span, stmts: vec![st], tail: false }) },
    }
}
/// Effects in their standard order, each once.
pub fn sorted_effects(es: &[String]) -> Vec<String> {
    EFFECTS.iter().filter(|e| es.iter().any(|x| x == *e)).map(|e| e.to_string()).collect()
}

fn upper(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_uppercase())
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }
    fn span(&self) -> Span {
        self.toks[self.pos].span
    }
    fn prev(&self) -> Span {
        self.toks[self.pos.saturating_sub(1)].span
    }
    fn nl(&self) -> bool {
        self.toks[self.pos].nl && !self.free
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos].tok.clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }
    fn is(&self, p: &str) -> bool {
        matches!(self.peek(), Tok::P(q) if *q == p)
    }
    fn eat(&mut self, p: &str) -> bool {
        let r = self.is(p);
        if r {
            self.bump();
        }
        r
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == k)
    }
    fn kw(&mut self, k: &str) -> bool {
        let r = self.is_kw(k);
        if r {
            self.bump();
        }
        r
    }
    fn describe(&self) -> String {
        match self.peek() {
            Tok::Ident(s) => format!("`{s}`"),
            Tok::P(s) => format!("`{s}`"),
            Tok::Eof => "the end of the file".into(),
            Tok::Str(_) => "a string".into(),
            _ => "a number".into(),
        }
    }
    fn expect(&mut self, p: &str) -> Res<Span> {
        let s = self.span();
        if self.eat(p) {
            Ok(s)
        } else {
            err(s, format!("expected `{p}`, found {}", self.describe()))
        }
    }
    fn ident(&mut self, what: &str) -> Res<String> {
        match self.peek().clone() {
            Tok::Ident(s) if RESERVED.contains(&s.as_str()) => {
                err(self.span(), format!("expected {what}, but `{s}` is a keyword"))
            }
            Tok::Ident(s) => {
                self.bump();
                Ok(s)
            }
            _ => err(self.span(), format!("expected {what}, found {}", self.describe())),
        }
    }
    fn mode(&mut self) -> Mode {
        if self.kw("edit") {
            Mode::Mut
        } else if self.kw("take") {
            Mode::Own
        } else {
            Mode::Borrow
        }
    }
    /// Parses `f` with a different newline / struct-literal context.
    fn with<T>(&mut self, free: bool, no_struct: bool, f: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        let old = (self.free, self.no_struct);
        self.free = free;
        self.no_struct = no_struct;
        let r = f(self);
        (self.free, self.no_struct) = old;
        r
    }
    /// Comma-separated items up to `close`; the opener is already consumed.
    fn list<T>(&mut self, close: &str, mut f: impl FnMut(&mut Self) -> Res<T>) -> Res<Vec<T>> {
        self.with(true, false, |p| {
            let mut v = Vec::new();
            while !p.is(close) {
                v.push(f(p)?);
                if !p.eat(",") {
                    break;
                }
            }
            p.expect(close)?;
            Ok(v)
        })
    }

    fn ty(&mut self) -> Res<TypeExpr> {
        let s = self.span();
        if self.eat("(") {
            let t = self.ty()?;
            self.expect(")")?;
            return Ok(t);
        }
        if self.kw("extern") {
            if !self.kw("vow") {
                return err_help(self.span(), format!("expected `vow`, found {}", self.describe()), "a C function pointer is written like this: extern vow(I32) -> I32");
            }
            self.expect("(")?;
            let mut args = self.list(")", |p| p.ty())?;
            let end = s.to(self.prev());
            args.push(if self.eat("->") { self.ty()? } else { TypeExpr { name: "Unit".into(), args: vec![], span: end } });
            return Ok(TypeExpr { name: "extern:".into(), args, span: s.to(self.prev()) });
        }
        if self.kw("vow") {
            self.expect("(")?;
            let mut sig = String::from("vow:");
            let mut args = self.list(")", |p| {
                sig.push(match p.mode() {
                    Mode::Borrow => 'b',
                    Mode::Mut => 'm',
                    Mode::Own => 'o',
                });
                p.ty()
            })?;
            let end = s.to(self.prev());
            args.push(if self.eat("->") { self.ty()? } else { TypeExpr { name: "Unit".into(), args: vec![], span: end } });
            sig.push(':');
            if self.kw("uses") {
                let mut es = vec![self.effect()?];
                // A comma may also start the next parameter.
                while self.is(",") && matches!(&self.toks[self.pos + 1].tok, Tok::Ident(e) if EFFECTS.contains(&e.as_str())) {
                    self.bump();
                    es.push(self.effect()?);
                }
                sig += &sorted_effects(&es).join(",");
            }
            return Ok(TypeExpr { name: sig, args, span: s.to(self.prev()) });
        }
        let name = self.ident("a type")?;
        if name == "Array" && self.is("<") {
            let (t, n) = self.with(true, false, |p| {
                p.bump();
                let t = p.ty()?;
                p.expect(",")?;
                let at = p.span();
                let Tok::Int(n) = p.bump() else { return err(at, "expected the length of the array") };
                if !(1..=1 << 30).contains(&n) {
                    return err(at, "an array holds at least one element, and at most 1073741824");
                }
                p.expect(">")?;
                Ok((t, n))
            })?;
            return Ok(TypeExpr { name: format!("Array#{n}"), args: vec![t], span: s.to(self.prev()) });
        }
        let args = if self.eat("<") { self.list(">", |p| p.ty())? } else { vec![] };
        Ok(TypeExpr { name, args, span: s.to(self.prev()) })
    }
    fn generics(&mut self) -> Res<Vec<String>> {
        if self.eat("<") {
            self.list(">", |p| p.ident("a type parameter"))
        } else {
            Ok(vec![])
        }
    }

    /// Type parameters with the pacts they must keep: `<T: Ordered + Shape>`.
    fn bounded(&mut self) -> Res<(Vec<String>, Vec<Bound>)> {
        let mut bounds = Vec::new();
        if !self.eat("<") {
            return Ok((vec![], bounds));
        }
        let names = self.list(">", |p| {
            let param = p.ident("a type parameter")?;
            if p.eat(":") {
                loop {
                    let span = p.span();
                    bounds.push(Bound { param: param.clone(), pact: p.ident("a pact")?, span });
                    if !p.eat("+") {
                        break;
                    }
                }
            }
            Ok(param)
        })?;
        Ok((names, bounds))
    }
    fn effect(&mut self) -> Res<String> {
        let s = self.span();
        let e = self.ident("an effect")?;
        if !EFFECTS.contains(&e.as_str()) {
            return err_help(s, format!("unknown effect `{e}`"), format!("effects are: {}", EFFECTS.join(", ")));
        }
        Ok(e)
    }
    /// The functions inside a pact or `keeps`; the `{` is already consumed.
    fn members(&mut self, pact: bool) -> Res<Vec<FnDecl>> {
        let mut v = Vec::new();
        while !self.eat("}") {
            let s = self.span();
            if !self.kw("vow") {
                return err(s, format!("expected `vow`, found {}", self.describe()));
            }
            let f = self.func(if pact { FnKind::Required } else { FnKind::Normal })?;
            if !f.generics.is_empty() {
                return err(f.span, "functions in a pact cannot have their own type parameters yet");
            }
            v.push(f);
        }
        Ok(v)
    }

    fn item(&mut self) -> Res<Item> {
        let s = self.span();
        if self.kw("pact") {
            let name = self.type_name()?;
            self.expect("{")?;
            return Ok(Item::Pact(PactDecl { name, fns: self.members(true)?, span: s }));
        }
        if matches!(self.peek(), Tok::Ident(n) if upper(n)) {
            let name = self.ident("a type")?;
            let (generics, bounds) = self.bounded()?;
            let span = s.to(self.prev());
            let ty = TypeExpr { name, args: generics.iter().map(|g| TypeExpr { name: g.clone(), args: vec![], span }).collect(), span };
            if !self.kw("keeps") {
                return err_help(self.span(), format!("expected `keeps`, found {}", self.describe()), "for example: Circle keeps Shape { ... }");
            }
            let span = self.span();
            let pact = self.type_name()?;
            self.expect("{")?;
            return Ok(Item::Keep(KeepDecl { pact, generics, bounds, ty, fns: self.members(false)?, span }));
        }
        let danger = self.kw("unsafe");
        let kind = if self.kw("builtin") {
            FnKind::Builtin
        } else if self.kw("extern") {
            FnKind::Extern
        } else {
            FnKind::Normal
        };
        let mut link = None;
        if kind == FnKind::Extern {
            if let Tok::Str(p) = self.peek().clone() {
                let span = self.span();
                self.bump();
                let [StrTok::Lit(b)] = p.as_slice() else { return err(span, "expected the name of a library") };
                let n = String::from_utf8_lossy(b).to_string();
                let plain = |c: char| c.is_alphanumeric() || " _-+./".contains(c);
                if n.is_empty() || n.starts_with('-') || !n.chars().all(plain) {
                    return err(span, "this is not a library name or a file path");
                }
                link = Some(n);
            }
            if link.is_none() && !danger && self.is_kw("record") {
                self.bump();
                let name = self.type_name()?;
                let layout = if self.eat("{") { Layout::C } else { Layout::Opaque };
                let fields = if layout == Layout::C { self.fields()? } else { vec![] };
                if layout == Layout::C && fields.is_empty() {
                    return err_help(s, "a C structure needs at least one field", "leave out the braces if C keeps its fields to itself");
                }
                return Ok(Item::Adt(AdtDecl { variants: vec![(name.clone(), fields)], name, generics: vec![], is_enum: false, layout, span: s }));
            }
        }
        if self.kw("vow") {
            let mut f = self.func(kind)?;
            f.danger |= danger;
            f.link = link;
            return Ok(Item::Fn(f));
        }
        if kind != FnKind::Normal || danger {
            return err(self.span(), format!("expected `vow`, found {}", self.describe()));
        }
        if self.kw("record") {
            let name = self.type_name()?;
            let generics = self.generics()?;
            self.expect("{")?;
            let fields = self.fields()?;
            return Ok(Item::Adt(AdtDecl { variants: vec![(name.clone(), fields)], name, generics, is_enum: false, layout: Layout::Vow, span: s }));
        }
        if self.kw("choice") {
            let name = self.type_name()?;
            let generics = self.generics()?;
            self.expect("{")?;
            let mut variants = Vec::new();
            while !self.eat("}") {
                let v = self.type_name()?;
                let mut n = 0;
                let tys = if self.eat("(") {
                    self.list(")", |p| {
                        n += 1;
                        Ok((format!("{}", n - 1), p.ty()?))
                    })?
                } else {
                    vec![]
                };
                variants.push((v, tys));
                if !self.eat(",") && !self.toks[self.pos].nl && !self.is("}") {
                    return err(self.span(), "expected `,` or a new line between variants");
                }
            }
            return Ok(Item::Adt(AdtDecl { name, generics, is_enum: true, layout: Layout::Vow, variants, span: s }));
        }
        if self.kw("const") {
            let name = self.ident("a constant name")?;
            self.expect(":")?;
            let ty = self.ty()?;
            self.expect("=")?;
            return Ok(Item::Const(name, ty, self.expr()?, s));
        }
        if self.kw("import") {
            if let Tok::Str(parts) = self.bump() {
                if let [StrTok::Lit(b)] = parts.as_slice() {
                    return Ok(Item::Import(String::from_utf8_lossy(b).into(), s.to(self.prev())));
                }
            }
            return err_help(s, "expected a file path", "for example: import \"shapes.vow\"");
        }
        err_help(s, format!("expected a declaration, found {}", self.describe()), "a file contains `vow`, `record`, `choice`, `pact`, `const` and `import` items")
    }
    fn type_name(&mut self) -> Res<String> {
        let s = self.span();
        let n = self.ident("a name")?;
        if !upper(&n) {
            return err(s, format!("`{n}` must start with a capital letter"));
        }
        Ok(n)
    }
    fn fields(&mut self) -> Res<Vec<(String, TypeExpr)>> {
        let mut v = Vec::new();
        while !self.eat("}") {
            let n = self.ident("a field name")?;
            self.expect(":")?;
            v.push((n, self.ty()?));
            if !self.eat(",") && !self.toks[self.pos].nl && !self.is("}") {
                return err(self.span(), "expected `,` or a new line between fields");
            }
        }
        Ok(v)
    }
    fn func(&mut self, kind: FnKind) -> Res<FnDecl> {
        let s = self.span();
        let name = self.ident("a function name")?;
        if upper(&name) {
            return err(s, "function names start with a lowercase letter");
        }
        let (generics, bounds) = self.bounded()?;
        self.expect("(")?;
        let mut variadic = false;
        let mut params = self.list(")", |p| {
            let ps = p.span();
            if variadic {
                return err(ps, "nothing can follow `...`");
            }
            if kind == FnKind::Extern && p.eat("...") {
                variadic = true;
                return Ok(Param { name: String::new(), mode: Mode::Own, ty: TypeExpr { name: "Unit".into(), args: vec![], span: ps }, span: ps });
            }
            let name = p.ident("a parameter name")?;
            p.expect(":")?;
            let mode = p.mode();
            Ok(Param { name, mode, ty: p.ty()?, span: ps })
        })?;
        if variadic {
            params.pop();
        }
        let ret = if self.eat("->") { Some(self.ty()?) } else { None };
        let (mut effects, mut requires, mut ensures) = (vec![], vec![], vec![]);
        let mut symbol = None;
        loop {
            if self.kw("uses") {
                loop {
                    effects.push(self.effect()?);
                    if !self.eat(",") {
                        break;
                    }
                }
            } else if self.kw("expects") {
                requires.push(self.with(false, true, |p| p.expr())?);
            } else if self.kw("promises") {
                ensures.push(self.with(false, true, |p| p.expr())?);
            } else {
                break;
            }
        }
        if kind == FnKind::Extern {
            effects.push("Foreign".into());
            if self.eat("=") {
                let at = self.span();
                symbol = match self.bump() {
                    Tok::Str(p) => match p.as_slice() {
                        [StrTok::Lit(b)] if !b.is_empty() && b.iter().all(|c| c.is_ascii_alphanumeric() || b"_$.@?".contains(c)) => Some(String::from_utf8_lossy(b).to_string()),
                        _ => return err(at, "this is not the name of a C function"),
                    },
                    _ => return err_help(at, "expected the name of the C function", "for example: extern vow message_box(...) -> I32 = \"MessageBoxW\""),
                };
            }
        }
        let danger = kind == FnKind::Extern;
        // A pact may give a function a default body.
        let kind = if kind == FnKind::Required && self.is("{") { FnKind::Normal } else { kind };
        if kind == FnKind::Required && requires.len() + ensures.len() > 0 {
            return err(s, "only functions with a body can have `expects` and `promises`");
        }
        let body = if kind == FnKind::Normal { Some(self.block()?) } else { None };
        Ok(FnDecl { id: 0, name, generics, bounds, self_ty: None, params, ret, effects, requires, ensures, body, kind, danger, link: None, symbol, variadic, span: s })
    }

    fn block(&mut self) -> Res<Block> {
        let s = self.expect("{")?;
        self.with(false, false, |p| {
            let mut stmts = Vec::new();
            let mut tail = false;
            loop {
                while p.eat(";") {
                    tail = false;
                }
                if p.eat("}") {
                    break;
                }
                if !stmts.is_empty() && !p.nl() && !matches!(p.toks[p.pos - 1].tok, Tok::P(";")) {
                    return err_help(p.span(), format!("unexpected {} after this statement", p.describe()), "put each statement on its own line; to continue an expression, end the line with its operator");
                }
                let st = p.stmt()?;
                tail = matches!(st.kind, St::Expr(_));
                stmts.push(st);
            }
            Ok(Block { stmts, tail, span: s.to(p.prev()) })
        })
    }
    fn stmt(&mut self) -> Res<Stmt> {
        let s = self.span();
        let mutable = self.is_kw("var");
        let kind = if self.kw("let") || self.kw("var") {
            let name = self.ident("a variable name")?;
            let ty = if self.eat(":") { Some(self.ty()?) } else { None };
            self.expect("=")?;
            St::Let { name, mutable, ty, init: self.expr()? }
        } else if self.kw("while") {
            let c = self.with(false, true, |p| p.expr())?;
            St::While(c, self.block()?)
        } else if self.kw("for") {
            let mut name = self.ident("a variable name")?;
            let mut index = None;
            if self.eat(",") {
                index = Some(std::mem::replace(&mut name, self.ident("a variable name")?));
            }
            if !self.kw("in") {
                return err(self.span(), "expected `in`");
            }
            let par = self.kw("parallel");
            let mode = self.mode();
            let a = self.with(false, true, |p| p.expr())?;
            if self.is("..") && index.is_some() {
                return err(self.span(), "a range has no separate index");
            }
            if self.eat("..") {
                let b = self.with(false, true, |p| p.expr())?;
                St::ForRange(name, a, b, self.block()?, par)
            } else {
                St::ForEach(index, name, mode, a, self.block()?, par)
            }
        } else {
            let e = self.expr()?;
            let op = match self.peek() {
                Tok::P("=") => Some(None),
                Tok::P("+=") => Some(Some(Op::Add)),
                Tok::P("-=") => Some(Some(Op::Sub)),
                Tok::P("*=") => Some(Some(Op::Mul)),
                Tok::P("/=") => Some(Some(Op::Div)),
                Tok::P("%=") => Some(Some(Op::Rem)),
                _ => None,
            };
            match op {
                Some(op) => {
                    self.bump();
                    St::Assign(e, op, self.expr()?)
                }
                None => St::Expr(e),
            }
        };
        Ok(Stmt { kind, span: s.to(self.prev()) })
    }

    pub fn expr(&mut self) -> Res<Expr> {
        self.binary(1)
    }
    fn binop(&self) -> Option<(Op, u8, usize)> {
        let Tok::P(p) = self.peek() else { return None };
        if self.nl() {
            return None;
        }
        let next = &self.toks[(self.pos + 1).min(self.toks.len() - 1)];
        if *p == ">" && next.tok == Tok::P(">") && next.span.start == self.span().end {
            return Some((Op::Shr, 7, 2));
        }
        Some(match *p {
            "||" => (Op::Or, 1, 1),
            "&&" => (Op::And, 2, 1),
            "==" => (Op::Eq, 3, 1),
            "!=" => (Op::Ne, 3, 1),
            "<" => (Op::Lt, 3, 1),
            "<=" => (Op::Le, 3, 1),
            ">" => (Op::Gt, 3, 1),
            ">=" => (Op::Ge, 3, 1),
            "|" => (Op::BitOr, 4, 1),
            "^" => (Op::BitXor, 5, 1),
            "&" => (Op::BitAnd, 6, 1),
            "<<" => (Op::Shl, 7, 1),
            "+" => (Op::Add, 8, 1),
            "-" => (Op::Sub, 8, 1),
            "+%" => (Op::WAdd, 8, 1),
            "-%" => (Op::WSub, 8, 1),
            "*" => (Op::Mul, 9, 1),
            "/" => (Op::Div, 9, 1),
            "%" => (Op::Rem, 9, 1),
            "*%" => (Op::WMul, 9, 1),
            _ => return None,
        })
    }
    fn binary(&mut self, min: u8) -> Res<Expr> {
        let mut l = self.unary()?;
        while let Some((op, prec, n)) = self.binop() {
            if prec < min {
                break;
            }
            for _ in 0..n {
                self.bump();
            }
            let r = self.binary(prec + 1)?;
            if prec == 3 && matches!(self.binop(), Some((_, 3, _))) {
                return err_help(self.span(), "comparisons cannot be chained", "combine them with `&&`");
            }
            let span = l.span.to(r.span);
            l = Expr { kind: Ex::Bin(op, Box::new(l), Box::new(r)), span };
        }
        Ok(l)
    }
    fn unary(&mut self) -> Res<Expr> {
        let s = self.span();
        let mk: fn(Box<Expr>) -> Ex = match self.peek() {
            Tok::P("-") => Ex::Neg,
            Tok::P("!") => Ex::Not,
            Tok::P("~") => Ex::BitNot,
            Tok::P("*") => Ex::Deref,
            _ => {
                let e = self.postfix()?;
                return self.casts(e);
            }
        };
        let minus = self.is("-");
        self.bump();
        // `-1 as U8` converts minus one, so a sign belongs to its literal.
        if minus && matches!(self.peek(), Tok::Int(_) | Tok::Float(_)) {
            let e = self.postfix()?;
            let span = s.to(e.span);
            return self.casts(Expr { kind: mk(Box::new(e)), span });
        }
        let e = self.unary()?;
        let span = s.to(e.span);
        Ok(Expr { kind: mk(Box::new(e)), span })
    }
    fn casts(&mut self, mut e: Expr) -> Res<Expr> {
        while self.is_kw("as") && !self.nl() {
            self.bump();
            let wrap = self.eat("%");
            let t = self.ty()?;
            let span = e.span.to(t.span);
            e = Expr { kind: Ex::Cast(Box::new(e), t, wrap), span };
        }
        Ok(e)
    }
    fn args(&mut self) -> Res<Vec<Arg>> {
        self.list(")", |p| Ok(Arg { mode: p.mode(), expr: p.expr()? }))
    }
    fn postfix(&mut self) -> Res<Expr> {
        let mut e = self.primary()?;
        loop {
            let kind = if self.eat(".") {
                let n = self.ident("a field or function name")?;
                if self.is("(") && !self.nl() {
                    self.bump();
                    Ex::Method(Box::new(e.clone()), n, self.args()?)
                } else {
                    Ex::Field(Box::new(e.clone()), n)
                }
            } else if self.nl() {
                break;
            } else if self.eat("[") {
                let i = self.with(true, false, |p| {
                    let i = p.expr()?;
                    p.expect("]")?;
                    Ok(i)
                })?;
                Ex::Index(Box::new(e.clone()), Box::new(i))
            } else if self.eat("(") {
                Ex::Apply(Box::new(e.clone()), self.args()?)
            } else if self.eat("?") {
                Ex::Try(Box::new(e.clone()))
            } else {
                break;
            };
            e = Expr { kind, span: e.span.to(self.prev()) };
        }
        Ok(e)
    }
    fn if_expr(&mut self) -> Res<Expr> {
        let s = self.prev();
        let c = self.with(false, true, |p| p.expr())?;
        let t = self.block()?;
        let mut els = None;
        if self.kw("else") {
            els = Some(Box::new(if self.kw("if") {
                self.if_expr()?
            } else {
                let b = self.block()?;
                Expr { span: b.span, kind: Ex::Block(b) }
            }));
        }
        Ok(Expr { kind: Ex::If(Box::new(c), t, els), span: s.to(self.prev()) })
    }
    fn primary(&mut self) -> Res<Expr> {
        let s = self.span();
        let kind = match self.peek().clone() {
            Tok::Int(v) => {
                self.bump();
                Ex::Int(v)
            }
            Tok::Float(v) => {
                self.bump();
                Ex::Float(v)
            }
            Tok::Byte(v) => {
                self.bump();
                Ex::Byte(v)
            }
            Tok::Str(parts) => {
                self.bump();
                let mut v = Vec::new();
                for p in parts {
                    v.push(match p {
                        StrTok::Lit(b) => Part::Lit(b),
                        StrTok::Code(a, b) => {
                            let toks = lex(self.src, s.file, a, b)?;
                            let mut sub = Parser { src: self.src, toks, pos: 0, free: true, no_struct: false };
                            let e = sub.expr()?;
                            if *sub.peek() != Tok::Eof {
                                return err(sub.span(), "unexpected text in this interpolation");
                            }
                            Part::Expr(e)
                        }
                    });
                }
                Ex::Str(v)
            }
            Tok::P("(") => {
                self.bump();
                let mut e = self.with(true, false, |p| {
                    let e = p.expr()?;
                    p.expect(")")?;
                    Ok(e)
                })?;
                e.span = s.to(self.prev());
                return Ok(e);
            }
            Tok::P("[") => {
                self.bump();
                Ex::List(self.list("]", |p| p.expr())?)
            }
            Tok::P("{") => Ex::Block(self.block()?),
            Tok::P("|" | "||") => {
                let mut ps = Vec::new();
                if !self.eat("||") {
                    self.bump();
                    ps = self.list("|", |p| {
                        let span = p.span();
                        let name = p.ident("a parameter name")?;
                        let ty = if p.eat(":") { Some((p.mode(), p.ty()?)) } else { None };
                        Ok(CParam { name, ty, span })
                    })?;
                }
                let ret = if self.eat("->") { Some(self.ty()?) } else { None };
                let body = as_expr(self.stmt()?);
                Ex::Closure(ps, ret, Box::new(body))
            }
            Tok::Ident(w) => match w.as_str() {
                "true" | "false" => {
                    self.bump();
                    Ex::Bool(w == "true")
                }
                "if" => {
                    self.bump();
                    return self.if_expr();
                }
                "when" => {
                    self.bump();
                    let mode = self.mode();
                    let e = self.with(false, true, |p| p.expr())?;
                    self.expect("{")?;
                    let arms = self.with(false, false, |p| {
                        let mut arms = Vec::new();
                        while !p.eat("}") {
                            let pat = p.pat()?;
                            p.expect("=>")?;
                            let st = p.stmt()?;
                            arms.push((pat, as_expr(st)));
                            if !p.eat(",") && !p.nl() && !p.is("}") {
                                return err(p.span(), "expected `,` or a new line between match arms");
                            }
                        }
                        Ok(arms)
                    })?;
                    Ex::Match(mode, Box::new(e), arms)
                }
                "unsafe" => {
                    self.bump();
                    Ex::Unsafe(self.block()?)
                }
                "return" => {
                    self.bump();
                    let none = self.nl() || self.is("}") || self.is(";") || self.is(",");
                    Ex::Return(if none { None } else { Some(Box::new(self.expr()?)) })
                }
                "spawn" => {
                    self.bump();
                    Ex::Spawn(Box::new(self.postfix()?))
                }
                "break" => {
                    self.bump();
                    Ex::Break
                }
                "continue" => {
                    self.bump();
                    Ex::Continue
                }
                _ => {
                    let n = self.ident("an expression")?;
                    if self.is("(") && !self.nl() {
                        self.bump();
                        Ex::Call(n, self.args()?)
                    } else if self.is("{") && upper(&n) && !self.no_struct {
                        self.bump();
                        Ex::Struct(
                            n,
                            self.list("}", |p| {
                                let f = p.ident("a field name")?;
                                p.expect(":")?;
                                Ok((f, p.expr()?))
                            })?,
                        )
                    } else {
                        Ex::Name(n)
                    }
                }
            },
            _ => return err(s, format!("expected an expression, found {}", self.describe())),
        };
        Ok(Expr { kind, span: s.to(self.prev()) })
    }
    fn pat(&mut self) -> Res<Pat> {
        let s = self.span();
        let neg = self.eat("-");
        let kind = match self.bump() {
            Tok::Int(v) => Pk::Int(if neg { -v } else { v }),
            _ if neg => return err(s, "expected a number"),
            Tok::Byte(v) => Pk::Int(v as i128),
            Tok::Str(p) => match p.as_slice() {
                [StrTok::Lit(b)] => Pk::Str(b.clone()),
                _ => return err(s, "a pattern cannot contain interpolation"),
            },
            Tok::Ident(w) => match w.as_str() {
                "_" => Pk::Wild,
                "true" => Pk::Bool(true),
                "false" => Pk::Bool(false),
                w if RESERVED.contains(&w) => return err(s, "expected a pattern"),
                w if upper(w) => {
                    let sub = if self.eat("(") { self.list(")", |p| p.pat())? } else { vec![] };
                    Pk::Variant(w.to_string(), sub)
                }
                w => Pk::Bind(w.to_string()),
            },
            _ => return err(s, "expected a pattern"),
        };
        Ok(Pat { kind, span: s.to(self.prev()) })
    }
}
