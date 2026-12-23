//! Typed tree -> C. The C compiler then does the heavy optimisation.
//!
//! Ownership at run time: every owned value sits in a C variable registered in
//! the scope that must free it. Moving a named variable zeroes it, and freeing
//! a zeroed value is a no-op, so conditional moves need no extra flags.

use crate::ast::*;
use crate::check::*;
use crate::lexer::Span;
use std::collections::HashSet;
use std::fmt::Write;

macro_rules! w {
    ($s:expr, $($a:tt)*) => { writeln!($s, $($a)*).unwrap() };
}

struct Scope {
    drops: Vec<(String, Ty)>,
    is_loop: Option<usize>,
}

/// A place whose indices are evaluated but whose bounds are not yet checked.
enum Place {
    Var(String),
    Field(Box<Place>, usize),
    Index(Box<Place>, String, String),
    /// Its length is known.
    Array(Box<Place>, String, i128, String),
    Deref(Box<Place>),
}

pub struct Gen<'a> {
    c: &'a mut Checker,
    fns: &'a [TFn],
    loc: &'a dyn Fn(Span) -> String,
    types: String,
    protos: String,
    out: String,
    done_types: HashSet<Ty>,
    /// How many type definitions are unfinished.
    nest: usize,
    /// Types only used through pointers so far, defined once `nest` is 0.
    later: Vec<Ty>,
    /// Functions made from parallel loop bodies and `spawn`.
    threads: String,
    /// Locals below this id live outside the current parallel loop body...
    outside: usize,
    /// ...and these are the ones it uses, reached through `e`.
    captured: Vec<usize>,
    /// `e` holds the variables themselves, not pointers to them.
    by_value: bool,
    /// Result type of the C function being written.
    ret: Ty,
    helpers: HashSet<(&'static str, Ty)>,
    queue: Vec<(&'static str, Ty)>,
    n: usize,
    scopes: Vec<Scope>,
    f: usize,
    /// Whether the program has C pointers.
    raw: bool,
    links: Vec<String>,
}

fn mangle(t: &Ty) -> String {
    let (n, a) = t.head();
    let mut s = n.replace([':', ',', '#'], "_");
    for x in a {
        s += "$";
        s += &mangle(x);
    }
    s
}

fn c_str(b: &[u8]) -> String {
    let mut s = String::from("\"");
    for &c in b {
        match c {
            b'"' | b'\\' => {
                s.push('\\');
                s.push(c as char);
            }
            b'?' => s += "\\?",
            32..=126 => s.push(c as char),
            _ => write!(s, "\\{c:03o}").unwrap(),
        }
    }
    s + "\""
}

pub fn generate(c: &mut Checker, fns: &[TFn], main: Option<usize>, loc: &dyn Fn(Span) -> String) -> String {
    let mut g = Gen {
        c, fns, loc,
        types: String::new(), protos: String::new(), out: String::new(),
        done_types: HashSet::new(), nest: 0, later: vec![], threads: String::new(), outside: 0, captured: vec![], by_value: false, ret: Ty::Unit, helpers: HashSet::new(), queue: vec![], n: 0, scopes: vec![], f: 0, raw: false, links: vec![],
    };
    for i in 0..fns.len() {
        g.function(i);
    }
    if let Some(m) = main {
        let f = &fns[m];
        w!(g.out, "int main(int argc, char **argv) {{\n  vow_init(argc, argv);");
        if f.ret == Ty::Unit {
            w!(g.out, "  {}();\n  vow_leaks();\n  fflush(stdout);\n  return 0;\n}}", f.cname);
        } else {
            let t = g.ty(&f.ret);
            let d = g.helper("drop", &f.ret);
            w!(g.out, "  {t} r = {}();\n  int code = 0;\n  fflush(stdout);", f.cname);
            w!(g.out, "  if (r.tag == 1) {{ code = 1; fputs(\"error: \", stderr); vow_print(stderr, &r.v1.f0); }}");
            w!(g.out, "  {d}(&r);\n  vow_leaks();\n  return code;\n}}");
        }
    }
    while let Some((k, t)) = g.queue.pop() {
        g.helper_body(k, &t);
    }
    // Only programs that use the network, processes or windows get this part.
    let system = if g.out.contains("sys_") { include_str!("system.h") } else { "" };
    // The build step reads these lines.
    let mut native = String::new();
    if g.raw {
        w!(native, "#define VOW_RAW");
    }
    for l in &g.links {
        w!(native, "/* vow-link: {l} */");
    }
    if g.out.contains("native_open") {
        native += include_str!("native.h");
    }
    let files = if g.out.contains("dir_") || g.out.contains("DIR_") { include_str!("files.h") } else { "" };
    let secret = if g.out.contains("secret_") { include_str!("secret.h") } else { "" };
    format!("{}\n{system}\n{files}\n{secret}\n{native}\n{}\n{}\n{}\n{}", include_str!("runtime.h"), g.types, g.protos, g.threads, g.out)
}

impl<'a> Gen<'a> {
    // ---- types ----

    fn ty(&mut self, t: &Ty) -> String {
        match t {
            Ty::Int(k) => format!("{}int{}_t", if k.signed { "" } else { "u" }, k.bits),
            Ty::Float => "double".into(),
            Ty::F32 => "float".into(),
            Ty::Ptr(_) | Ty::MutPtr(_) | Ty::CFn(_) => {
                self.raw = true;
                "Raw".into()
            }
            Ty::Bool => "bool".into(),
            Ty::Str => "Str".into(),
            Ty::Unit | Ty::Never => "Unit".into(),
            Ty::Fn(..) => "Fn".into(),
            _ => {
                let n = format!("T${}", mangle(t));
                if self.done_types.insert(t.clone()) {
                    self.nest += 1;
                    self.define(t, &n);
                    self.nest -= 1;
                    while self.nest == 0 {
                        let Some(t) = self.later.pop() else { break };
                        self.ty(&t);
                    }
                }
                n
            }
        }
    }
    fn define(&mut self, t: &Ty, n: &str) {
        match t {
            Ty::Channel(e) => {
                w!(self.types, "typedef struct {n} {{ Chan *ptr; }} {n};");
                self.later.push((**e).clone());
            }
            Ty::Handle(_) => w!(self.types, "typedef struct {n} {{ Shared *ptr; }} {n};"),
            Ty::Array(e, k) => {
                let e = self.ty(e);
                w!(self.types, "typedef struct {n} {{ {e} a[{k}]; }} {n};");
            }
            Ty::List(e) | Ty::Box(e) | Ty::Task(e) => {
                // The element may still be incomplete here; a pointer is enough.
                let en = match &**e {
                    Ty::List(_) | Ty::Box(_) | Ty::Task(_) | Ty::Channel(_) | Ty::Handle(_) | Ty::Array(..) | Ty::Adt(..) => format!("struct T${}", mangle(e)),
                    e => self.ty(e),
                };
                let extra = match t {
                    Ty::List(_) => " int64_t len, cap;",
                    Ty::Task(_) => " pthread_t thread;",
                    _ => "",
                };
                w!(self.types, "typedef struct {n} {{ {en} *ptr;{extra} }} {n};");
                self.later.push((**e).clone());
            }
            _ => {
                let a = self.c.adt(t);
                let mut s = format!("typedef struct {n} {{");
                if a.is_enum {
                    s += " int32_t tag; union {";
                }
                for (i, (_, fs)) in a.variants.iter().enumerate() {
                    if a.is_enum {
                        s += " struct {";
                    }
                    for (j, (_, ft)) in fs.iter().enumerate() {
                        let ft = self.ty(ft);
                        write!(s, " {ft} f{j};").unwrap();
                    }
                    if a.is_enum {
                        write!(s, " }} v{i};").unwrap();
                    }
                }
                if a.is_enum {
                    s += " };";
                }
                w!(self.types, "{s} }} {n};");
            }
        }
    }

    // ---- per-type helpers: drop, clone, eq, show, hash ----

    fn helper(&mut self, k: &'static str, t: &Ty) -> String {
        if *t == Ty::Str {
            return match k {
                "show" => "show_quoted".into(),
                "hash" => "hash_bytes".into(),
                k => format!("str_{k}"),
            };
        }
        let n = format!("{k}${}", mangle(t));
        if self.helpers.insert((k, t.clone())) {
            let sig = self.helper_sig(k, t);
            w!(self.protos, "{sig};");
            self.queue.push((k, t.clone()));
        }
        n
    }
    fn helper_sig(&mut self, k: &str, t: &Ty) -> String {
        let c = self.ty(t);
        let n = format!("{k}${}", mangle(t));
        match k {
            "drop" => format!("static void {n}({c} *a)"),
            "clone" => format!("static {c} {n}(const {c} *a)"),
            "eq" => format!("static bool {n}(const {c} *a, const {c} *b)"),
            "show" => format!("static void {n}(Str *o, const {c} *a)"),
            _ => format!("static uint64_t {n}(uint64_t h, const {c} *a)"),
        }
    }
    /// C statement applying helper `k` to the field expression `a` (and `b`).
    fn apply(&mut self, k: &'static str, t: &Ty, a: &str, b: &str) -> String {
        if (k == "drop" || k == "clone") && self.c.is_copy(t) {
            return if k == "drop" { String::new() } else { format!("{b} = {a};") };
        }
        let h = self.helper(k, t);
        match k {
            "drop" => format!("{h}(&{a});"),
            "clone" => format!("{b} = {h}(&{a});"),
            "eq" => format!("if (!{h}(&{a}, &{b})) return false;"),
            "show" => format!("{h}(o, &{a});"),
            _ => format!("h = {h}(h, &{a});"),
        }
    }
    fn helper_body(&mut self, k: &'static str, t: &Ty) {
        let sig = self.helper_sig(k, t);
        let put = |s: &str| format!("str_put(o, {}, {});", c_str(s.as_bytes()), s.len());
        let mut b = String::new();
        match t {
            Ty::List(e) => {
                let et = self.ty(e);
                let el = self.apply(k, e, "a->ptr[i]", if k == "clone" { "r.ptr[i]" } else { "b->ptr[i]" });
                let each = format!("for (int64_t i = 0; i < a->len; i++) {{ {el} }}");
                match k {
                    "drop" => {
                        if !el.is_empty() {
                            w!(b, "{each}");
                        }
                        w!(b, "vow_free(a->ptr);");
                    }
                    "clone" => {
                        let c = self.ty(t);
                        w!(b, "{c} r = {{0}};\nif (!a->len) return r;\nr.ptr = vow_alloc(a->len * sizeof({et})); r.len = r.cap = a->len;");
                        if self.c.is_copy(e) {
                            w!(b, "memcpy(r.ptr, a->ptr, a->len * sizeof({et}));");
                        } else {
                            w!(b, "{each}");
                        }
                        w!(b, "return r;");
                    }
                    "eq" => w!(b, "if (a->len != b->len) return false;\n{each}\nreturn true;"),
                    "show" => w!(b, "{}\nfor (int64_t i = 0; i < a->len; i++) {{ if (i) {} {el} }}\n{}", put("["), put(", "), put("]")),
                    _ => w!(b, "{each}\nreturn hash_mix(h, a->len);"),
                }
            }
            Ty::Box(e) => {
                let et = self.ty(e);
                let el = self.apply(k, e, "a->ptr[0]", if k == "clone" { "r.ptr[0]" } else { "b->ptr[0]" });
                match k {
                    "drop" => w!(b, "if (!a->ptr) return;\n{el}\nvow_free(a->ptr);"),
                    "clone" => {
                        let c = self.ty(t);
                        w!(b, "{c} r = {{vow_alloc(sizeof({et}))}};\n{el}\nreturn r;");
                    }
                    "eq" => w!(b, "{el}\nreturn true;"),
                    "show" => w!(b, "{el}"),
                    _ => w!(b, "{el}\nreturn h;"),
                }
            }
            Ty::Task(e) | Ty::Channel(e) => {
                let task = matches!(t, Ty::Task(_));
                let et = self.ty(e);
                match k {
                    "drop" => {
                        let el = self.apply(k, e, if task { "a->ptr[0]" } else { "v" }, "");
                        if task {
                            w!(b, "if (!a->ptr) return;\npthread_join(a->thread, 0);\n{el}\nvow_free(a->ptr);");
                        } else {
                            w!(b, "if (!a->ptr || !chan_release(a->ptr)) return;\n{et} v;\nwhile (chan_take(a->ptr, &v)) {{ {el} }}\nchan_free(a->ptr);");
                        }
                    }
                    "clone" => w!(b, "atomic_fetch_add(&a->ptr->refs, 1);\nreturn *a;"),
                    "eq" => w!(b, "return a->ptr == b->ptr;"),
                    "show" => w!(b, "{}", put(if task { "Task" } else { "Channel" })),
                    _ => w!(b, "return hash_mix(h, (uintptr_t)a->ptr);"),
                }
            }
            Ty::Array(e, n) => {
                let el = self.apply(k, e, "a->a[i]", "b->a[i]");
                let each = format!("for (int64_t i = 0; i < {n}; i++) {{ {el} }}");
                match k {
                    "clone" => w!(b, "return *a;"),
                    "eq" => w!(b, "{each}\nreturn true;"),
                    "show" => w!(b, "{}\nfor (int64_t i = 0; i < {n}; i++) {{ if (i) {} {el} }}\n{}", put("["), put(", "), put("]")),
                    "hash" => w!(b, "{each}\nreturn h;"),
                    _ => {}
                }
            }
            Ty::Handle(_) => match k {
                "drop" => w!(b, "shared_drop(a->ptr);"),
                "clone" => w!(b, "atomic_fetch_add(&a->ptr->refs, 1);\nreturn *a;"),
                "eq" => w!(b, "return a->ptr == b->ptr;"),
                "show" => w!(b, "{}", put("Handle")),
                _ => w!(b, "return hash_mix(h, (uintptr_t)a->ptr);"),
            },
            Ty::Fn(..) => match k {
                "drop" => w!(b, "if (a->drop) a->drop(a->env);"),
                "eq" => w!(b, "return a->code == b->code && a->env == b->env;"),
                "show" => w!(b, "{}", put("vow")),
                _ => w!(b, "return hash_mix(hash_mix(h, (uintptr_t)a->code), (uintptr_t)a->env);"),
            },
            Ty::Adt(..) => {
                let a = self.c.adt(t);
                if k == "clone" {
                    w!(b, "{} r = *a;", self.ty(t));
                }
                if a.is_enum {
                    match k {
                        "eq" => w!(b, "if (a->tag != b->tag) return false;"),
                        "hash" => w!(b, "h = hash_mix(h, a->tag);"),
                        _ => {}
                    }
                    w!(b, "switch (a->tag) {{");
                }
                for (i, (vn, fs)) in a.variants.iter().enumerate() {
                    let pre = if a.is_enum { format!("v{i}.") } else { String::new() };
                    if a.is_enum {
                        w!(b, "case {i}: {{");
                    }
                    if k == "show" {
                        w!(b, "{}", put(vn));
                        if !fs.is_empty() {
                            w!(b, "{}", put(if a.is_enum { "(" } else { " { " }));
                        }
                    }
                    for (j, (fname, ft)) in fs.iter().enumerate() {
                        if k == "show" {
                            let label = if a.is_enum { String::new() } else { format!("{fname}: ") };
                            w!(b, "{}", put(&format!("{}{label}", if j > 0 { ", " } else { "" })));
                        }
                        let x = format!("a->{pre}f{j}");
                        let y = if k == "clone" { format!("r.{pre}f{j}") } else { format!("b->{pre}f{j}") };
                        w!(b, "{}", self.apply(k, ft, &x, &y));
                    }
                    if k == "show" && !fs.is_empty() {
                        w!(b, "{}", put(if a.is_enum { ")" } else { " }" }));
                    }
                    if a.is_enum {
                        w!(b, "break; }}");
                    }
                }
                if a.is_enum {
                    w!(b, "}}");
                }
                match k {
                    "clone" => w!(b, "return r;"),
                    "eq" => w!(b, "return true;"),
                    "hash" => w!(b, "return h;"),
                    _ => {}
                }
            }
            _ => {
                let show = match t {
                    Ty::Int(k) if k.signed => "show_i(o, *a);",
                    Ty::Int(_) => "show_u(o, *a);",
                    Ty::Float => "show_f(o, *a);",
                    Ty::F32 => "show_f32(o, *a);",
                    Ty::Ptr(_) | Ty::MutPtr(_) | Ty::CFn(_) => "show_p(o, *a);",
                    Ty::Bool => "if (*a) str_put(o, \"true\", 4); else str_put(o, \"false\", 5);",
                    _ => "str_put(o, \"()\", 2);",
                };
                match k {
                    "eq" => w!(b, "return *a == *b;"),
                    "show" => w!(b, "{show}"),
                    "clone" => w!(b, "return *a;"),
                    "hash" if t.is_float() => w!(b, "double d = *a == 0 ? 0 : *a; uint64_t u; memcpy(&u, &d, 8); return hash_mix(h, u);"),
                    "hash" => w!(b, "return hash_mix(h, (uint64_t)*a);"),
                    _ => {}
                }
            }
        }
        w!(self.out, "{sig} {{\n{b}}}");
    }

    // ---- functions ----

    fn local_ref(&mut self, l: usize) -> String {
        if l < self.outside {
            if !self.captured.contains(&l) {
                self.captured.push(l);
            }
            return if self.by_value { format!("(e->x{l})") } else { format!("(*e->x{l})") };
        }
        match self.fns[self.f].locals[l].kind {
            LK::Owned => format!("x{l}"),
            _ => format!("(*x{l})"),
        }
    }
    fn at(&self, s: Span) -> String {
        c_str((self.loc)(s).as_bytes())
    }

    fn function(&mut self, i: usize) {
        self.f = i;
        let f = &self.fns[i];
        let ret = self.ty(&f.ret);
        let mut ps = Vec::new();
        for p in &f.params {
            let l = &f.locals[*p];
            let t = self.ty(&l.ty);
            ps.push(match l.kind {
                LK::Owned => format!("{t} x{p}"),
                LK::Ref => format!("const {t} *x{p}"),
                LK::RefMut => format!("{t} *restrict x{p}"),
            });
        }
        let ps = if ps.is_empty() { "void".to_string() } else { ps.join(", ") };
        let sig = |n: &str| format!("static {ret} {n}({ps})");
        match f.decl.kind {
            FnKind::Extern => {
                let r = if f.ret == Ty::Unit { "void" } else { &ret };
                let name = f.decl.symbol.as_ref().unwrap_or(&f.decl.name);
                let more = if f.decl.variadic { if f.params.is_empty() { "" } else { ", ..." } } else { "" };
                // Another name in C, so that it cannot clash with C's own headers.
                w!(self.protos, "extern {r} {}({ps}{more}) __asm__(VOW_SYMBOL {});", f.cname, c_str(name.as_bytes()));
                if let Some(l) = f.decl.link.clone().filter(|l| !self.links.contains(l)) {
                    self.links.push(l);
                }
                return;
            }
            FnKind::Builtin => {
                w!(self.protos, "static inline {ret} {}({ps});", f.cname);
                let b = self.builtin(f, &ret);
                w!(self.out, "static inline {ret} {}({ps}) {{ {b} }}", f.cname);
                return;
            }
            FnKind::Normal | FnKind::Required => {}
        }
        self.ret = f.ret.clone();
        w!(self.out, "/* {} */", f.decl.name);
        w!(self.protos, "{};", sig(&f.cname));
        let inner = if f.ensures.is_empty() { f.cname.clone() } else { format!("{}_body", f.cname) };
        w!(self.out, "{} {{", sig(&inner));
        self.scopes = vec![Scope { drops: vec![], is_loop: None }];
        for p in &f.params {
            let l = &f.locals[*p];
            if l.kind == LK::Owned {
                self.own(&format!("x{p}"), &l.ty);
            }
        }
        for e in &f.requires {
            self.contract(e, "a `expects` condition was not met by the caller");
        }
        let body = f.body.as_ref().unwrap();
        let v = self.val(body);
        if body.ty != Ty::Never {
            self.consume(&v);
            self.leave(0);
            w!(self.out, "return {v};");
        } else {
            w!(self.out, "__builtin_unreachable();");
        }
        w!(self.out, "}}");
        if !f.ensures.is_empty() {
            w!(self.out, "{} {{", sig(&f.cname));
            let names: Vec<_> = f.params.iter().map(|p| format!("x{p}")).collect();
            let r = f.result;
            let byval = f.locals[r].kind == LK::Owned;
            w!(self.out, "{ret} {} = {inner}({});", if byval { format!("x{r}") } else { "r_".into() }, names.join(", "));
            if !byval {
                w!(self.out, "const {ret} *x{r} = &r_;");
            }
            self.scopes = vec![Scope { drops: vec![], is_loop: None }];
            for e in &f.ensures {
                self.contract(e, "a `promises` condition was broken");
            }
            w!(self.out, "return {};\n}}", if byval { format!("x{r}") } else { "r_".into() });
        }
    }
    fn contract(&mut self, e: &TExpr, msg: &str) {
        self.enter();
        let v = self.val(e);
        let at = self.at(e.span);
        w!(self.out, "if (UNLIKELY(!{v})) vow_panic({at}, {});", c_str(msg.as_bytes()));
        self.exit();
    }

    /// Fills in the C template for a builtin; see lib/builtins.txt.
    fn builtin(&mut self, f: &TFn, ret: &str) -> String {
        let t = f.targs.first().cloned().unwrap_or(Ty::Unit);
        let ct = self.ty(&t);
        let first = f.params.first().map(|p| f.locals[*p].clone());
        let name = &f.decl.name;
        let mut keys = vec![name.clone()];
        if matches!(first, Some(Local { ty: Ty::List(_), .. })) {
            keys.insert(0, format!("{name}.list"));
        }
        if name == "clone" && self.c.is_copy(&t) {
            keys.insert(0, "clone.copy".into());
        }
        let all = include_str!("../lib/builtins.txt");
        let find = |k: &String| all.lines().find_map(|l| l.strip_prefix(k.as_str())?.strip_prefix(": "));
        let mut b = keys.iter().find_map(find).unwrap_or_else(|| panic!("builtin `{name}` has no implementation")).to_string();
        for k in ["clone", "hash"] {
            let tag = format!("@{}", k.to_uppercase());
            if b.contains(&tag) {
                b = b.replace(&tag, &self.helper(if k == "clone" { "clone" } else { "hash" }, &t));
            }
        }
        if b.contains("@DROP") {
            b = b.replace("@DROP", &self.apply("drop", &t, "x0->ptr[i]", ""));
        }
        let by_ptr = first.is_some_and(|l| l.kind != LK::Owned);
        b.replace("@T", &ct).replace("@R", ret).replace("@M", &c_str(name.as_bytes())).replace("@P", if by_ptr { "x0" } else { "&x0" })
    }

    // ---- scopes ----

    fn fresh(&mut self) -> String {
        self.n += 1;
        format!("t{}", self.n)
    }
    /// Makes the current scope responsible for freeing `name`.
    fn own(&mut self, name: &str, t: &Ty) {
        if !self.c.is_copy(t) {
            self.scopes.last_mut().unwrap().drops.push((name.into(), t.clone()));
        }
    }
    /// Ownership of a temporary has passed to someone else.
    fn consume(&mut self, name: &str) {
        for s in &mut self.scopes {
            s.drops.retain(|d| d.0 != name);
        }
    }
    fn enter(&mut self) {
        w!(self.out, "{{");
        self.scopes.push(Scope { drops: vec![], is_loop: None });
    }
    fn exit(&mut self) {
        self.leave(self.scopes.len() - 1);
        self.scopes.pop();
        w!(self.out, "}}");
    }
    /// Emits frees for all scopes from `depth` inwards.
    fn leave(&mut self, depth: usize) {
        let all: Vec<_> = self.scopes[depth..].iter().rev().flat_map(|s| s.drops.iter().rev().cloned()).collect();
        for (n, t) in all {
            let s = self.apply("drop", &t, &n, "");
            w!(self.out, "{s}");
        }
    }
    /// Stores the C expression `v` in a new temporary owned by this scope.
    fn temp(&mut self, t: &Ty, v: &str) -> String {
        let n = self.fresh();
        let c = self.ty(t);
        w!(self.out, "{c} {n} = {v};");
        self.own(&n, t);
        n
    }

    // ---- places ----

    fn prepare(&mut self, e: &TExpr) -> Place {
        match &e.kind {
            T::Local(l) => Place::Var(self.local_ref(*l)),
            T::Field(x, i) => Place::Field(Box::new(self.prepare(x)), *i),
            T::Deref(x) if x.ty.raw().is_some() => {
                let v = self.val(x);
                let v = self.temp(&x.ty, &v);
                let at = self.at(e.span);
                let c = self.ty(&e.ty);
                w!(self.out, "NOT_NULL({v}, {at});");
                Place::Var(format!("(*({c} *){v})"))
            }
            T::Deref(x) => Place::Deref(Box::new(self.prepare(x))),
            T::Index(x, i) => {
                let p = self.prepare(x);
                let i = self.val(i);
                let at = self.at(e.span);
                if let Ty::Array(_, n) = &x.ty {
                    return Place::Array(Box::new(p), i, *n, at);
                }
                Place::Index(Box::new(p), i, at)
            }
            _ => {
                let mut v = self.val(e);
                if self.c.is_copy(&e.ty) {
                    v = self.temp(&e.ty, &v);
                }
                Place::Var(v)
            }
        }
    }
    fn finish(&mut self, p: Place) -> String {
        match p {
            Place::Var(v) => v,
            Place::Field(p, i) => format!("{}.f{i}", self.finish(*p)),
            Place::Deref(p) => format!("(*{}.ptr)", self.finish(*p)),
            Place::Index(p, i, at) => {
                let b = self.finish(*p);
                w!(self.out, "BOUNDS({i}, {b}.len, {at});");
                format!("{b}.ptr[{i}]")
            }
            Place::Array(p, i, n, at) => {
                let b = self.finish(*p);
                w!(self.out, "BOUNDS({i}, {n}, {at});");
                format!("{b}.a[{i}]")
            }
        }
    }

    /// Evaluates arguments left to right, then resolves all places. Owned ones
    /// come back as values, borrowed ones as C lvalues.
    fn args(&mut self, args: &[(Mode, &TExpr)]) -> Vec<String> {
        let ps: Vec<Place> = args.iter().map(|(m, e)| if *m == Mode::Own { Place::Var(self.val(e)) } else { self.prepare(e) }).collect();
        ps.into_iter().map(|p| self.finish(p)).collect()
    }

    // ---- statements ----

    fn stmt(&mut self, s: &TStmt) {
        match s {
            TStmt::Let(l, e) => {
                let c = self.ty(&e.ty);
                w!(self.out, "{c} x{l};");
                self.enter();
                let v = self.val(e);
                self.consume(&v);
                w!(self.out, "x{l} = {v};");
                self.exit();
                self.own(&format!("x{l}"), &e.ty);
            }
            TStmt::Expr(e) => {
                self.enter();
                if is_place(e) {
                    let p = self.prepare(e);
                    self.finish(p);
                } else {
                    let v = self.val(e);
                    if self.c.is_copy(&e.ty) {
                        w!(self.out, "(void){v};");
                    }
                }
                self.exit();
            }
            TStmt::Assign(p, op, v, span) => {
                self.enter();
                match op {
                    Some(_) if p.ty == Ty::Str => {
                        let a = self.args(&[(Mode::Borrow, v), (Mode::Mut, p)]);
                        w!(self.out, "str_put(&{}, {}.ptr, {}.len);", a[1], a[0], a[0]);
                    }
                    _ => {
                        let val = self.val(v);
                        let pl = self.prepare(p);
                        let lv = self.finish(pl);
                        match op {
                            Some(op) => {
                                let r = self.arith(*op, &p.ty, &lv, &val, *span);
                                w!(self.out, "{lv} = {r};");
                            }
                            None => {
                                self.consume(&val);
                                let d = self.apply("drop", &p.ty, &lv, "");
                                w!(self.out, "{d} {lv} = {val};");
                            }
                        }
                    }
                }
                self.exit();
            }
            TStmt::While(c, b) => {
                let id = self.loop_start("for (;;) {");
                let t = self.fresh();
                w!(self.out, "bool {t};");
                self.enter();
                let v = self.val(c);
                w!(self.out, "{t} = {v};");
                self.exit();
                w!(self.out, "if (!{t}) break;");
                self.loop_end(id, b);
            }
            TStmt::Range(l, a, z, b, par) => {
                self.enter();
                let v = self.args(&[(Mode::Own, a), (Mode::Own, z)]);
                let c = self.ty(&a.ty);
                let i = self.fresh();
                let end = self.temp(&a.ty, &v[1]);
                if *par {
                    w!(self.out, "const {c} {i} = {};", v[0]);
                    self.parallel(*l, &format!("{c} "), &i, &format!("{i} < {end} ? (uint64_t){end} - (uint64_t){i} : 0"), &format!("const {c} x{l} = e->base + ({c})i;"), b);
                    self.exit();
                    return;
                }
                let id = self.loop_start(&format!("for ({c} {i} = {}; {i} < {end}; {i}++) {{\nconst {c} x{l} = {i};", v[0]));
                self.loop_end(id, b);
                self.exit();
            }
            TStmt::Each(ix, l, _, xs, b, par) => {
                self.enter();
                let p = self.prepare(xs);
                let lv = self.finish(p);
                let loc = self.fns[self.f].locals[*l].clone();
                let c = self.ty(&loc.ty);
                let (i, n, p) = (self.fresh(), self.fresh(), self.fresh());
                w!(self.out, "const int64_t {n} = {lv}.len; {c} *const {p} = {lv}.ptr;");
                let (from, at) = if *par { ("e->base".to_string(), "i") } else { (p.clone(), i.as_str()) };
                let mut bind = if loc.kind == LK::Owned { format!("const {c} x{l} = {from}[{at}];") } else { format!("{c} *const x{l} = &{from}[{at}];") };
                if let Some(ix) = ix {
                    bind = format!("const int64_t x{ix} = {at};\n{bind}");
                }
                if *par {
                    self.parallel(ix.unwrap_or(*l), &format!("{c} *"), &p, &n, &bind, b);
                    self.exit();
                    return;
                }
                let id = self.loop_start(&format!("for (int64_t {i} = 0; {i} < {n}; {i}++) {{\n{bind}"));
                self.loop_end(id, b);
                self.exit();
            }
        }
    }
    /// Turns a loop body into a C function that runs a block of iterations.
    /// Outer variables are reached through pointers in a struct called `e`.
    fn parallel(&mut self, first: usize, base_ty: &str, base: &str, count: &str, bind: &str, body: &TExpr) {
        self.n += 1;
        let id = self.n;
        let out = std::mem::take(&mut self.out);
        let scopes = std::mem::replace(&mut self.scopes, vec![Scope { drops: vec![], is_loop: Some(id) }]);
        let outside = std::mem::replace(&mut self.outside, first);
        let captured = std::mem::take(&mut self.captured);
        let by_value = std::mem::replace(&mut self.by_value, false);
        self.val(body);
        let text = std::mem::replace(&mut self.out, out);
        self.scopes = scopes;
        self.outside = outside;
        self.by_value = by_value;
        let used = std::mem::replace(&mut self.captured, captured);
        let mut fields = format!("{base_ty}base;");
        let mut init = base.to_string();
        for l in used {
            let t = self.fns[self.f].locals[l].ty.clone();
            let t = self.ty(&t);
            write!(fields, " {t} *x{l};").unwrap();
            let r = self.local_ref(l);
            write!(init, ", ({t} *)&{r}").unwrap();
        }
        w!(self.threads, "struct E{id} {{ {fields} }};");
        w!(self.threads, "static void par{id}(void *p, uint64_t from, uint64_t to) {{\nstruct E{id} *e = p;\nfor (uint64_t i = from; i < to; i++) {{\n{bind}\n{text}next{id}:;\n}}\n}}");
        w!(self.out, "struct E{id} e{id} = {{ {init} }};\nvow_par({count}, par{id}, &e{id});");
    }
    /// Turns a closure into a C function plus a struct of what it captures.
    fn closure(&mut self, c: &Closure, e: &TExpr) -> String {
        self.n += 1;
        let id = self.n;
        let own = c.mode == Mode::Own;
        let out = std::mem::take(&mut self.out);
        let scopes = std::mem::replace(&mut self.scopes, vec![Scope { drops: vec![], is_loop: None }]);
        let outside = std::mem::replace(&mut self.outside, c.first);
        let captured = std::mem::take(&mut self.captured);
        let by_value = std::mem::replace(&mut self.by_value, own);
        let old_ret = std::mem::replace(&mut self.ret, c.ret.clone());
        let ret = self.ty(&c.ret);
        let mut ps = vec!["void *p".to_string()];
        for p in &c.params {
            let l = self.fns[self.f].locals[*p].clone();
            let t = self.ty(&l.ty);
            ps.push(match l.kind {
                LK::Owned => format!("{t} x{p}"),
                LK::Ref => format!("const {t} *x{p}"),
                LK::RefMut => format!("{t} *x{p}"),
            });
            if l.kind == LK::Owned {
                self.own(&format!("x{p}"), &l.ty);
            }
        }
        let v = self.val(&c.body);
        if c.body.ty == Ty::Never {
            w!(self.out, "__builtin_unreachable();");
        } else {
            self.consume(&v);
            self.leave(0);
            w!(self.out, "return {v};");
        }
        let text = std::mem::replace(&mut self.out, out);
        self.scopes = scopes;
        self.outside = outside;
        self.by_value = by_value;
        self.ret = old_ret;
        let used = std::mem::replace(&mut self.captured, captured);
        let caps = if own { c.caps.clone() } else { used };
        let (mut fields, mut init, mut drops) = (String::new(), Vec::new(), String::new());
        for l in &caps {
            let ty = self.fns[self.f].locals[*l].ty.clone();
            let t = self.ty(&ty);
            if own {
                write!(fields, " {t} x{l};").unwrap();
                let v = self.val(&TExpr { kind: T::Local(*l), ty: ty.clone(), span: e.span });
                self.consume(&v);
                init.push(v);
                w!(drops, "{}", self.apply("drop", &ty, &format!("e->x{l}"), ""));
            } else {
                write!(fields, " {t} *x{l};").unwrap();
                let r = self.local_ref(*l);
                init.push(format!("({t} *)&{r}"));
            }
        }
        let some = !caps.is_empty();
        let get = if some { format!("struct C{id} *e = p;\n") } else { String::new() };
        if some {
            w!(self.threads, "struct C{id} {{{fields} }};");
        }
        w!(self.threads, "static {ret} closure{id}({}) {{\n{get}{text}}}", ps.join(", "));
        if own && some {
            w!(self.threads, "static void free{id}(void *p) {{\n{get}{drops}vow_free(p);\n}}");
            w!(self.out, "struct C{id} *c{id} = vow_alloc(sizeof *c{id});\n*c{id} = (struct C{id}){{ {} }};", init.join(", "));
            return self.temp(&e.ty, &format!("{{ closure{id}, c{id}, free{id} }}"));
        }
        let env = if some { format!("&c{id}") } else { "0".into() };
        if some {
            w!(self.out, "struct C{id} c{id} = {{ {} }};", init.join(", "));
        }
        self.temp(&e.ty, &format!("{{ closure{id}, {env}, 0 }}"))
    }
    fn spawn(&mut self, id: usize, args: &[(Mode, TExpr)], e: &TExpr) -> String {
        let vals: Vec<_> = args.iter().map(|a| self.val(&a.1)).collect();
        let Ty::Task(ret) = &e.ty else { unreachable!() };
        let rt = self.ty(ret);
        self.n += 1;
        let k = self.n;
        let mut fields = format!("{rt} *out;");
        let (mut pass, mut drops) = (Vec::new(), String::new());
        for (i, (m, a)) in args.iter().enumerate() {
            let t = self.ty(&a.ty);
            write!(fields, " {t} a{i};").unwrap();
            pass.push(format!("{}s.a{i}", if *m == Mode::Own { "" } else { "&" }));
            // The function only borrows this one, so the thread frees it.
            if *m != Mode::Own {
                w!(drops, "{}", self.apply("drop", &a.ty, &format!("s.a{i}"), ""));
            }
        }
        let call = format!("{}({})", self.fns[id].cname, pass.join(", "));
        let run = if **ret == Ty::Unit { format!("{call};\n*s.out = 0;") } else { format!("*s.out = {call};") };
        w!(self.threads, "struct S{k} {{ {fields} }};");
        w!(self.threads, "static void *spawn{k}(void *p) {{\nstruct S{k} s = *(struct S{k} *)p;\nvow_free(p);\n{run}\n{drops}return 0;\n}}");
        for v in &vals {
            self.consume(v);
        }
        let t = self.temp(&e.ty, &format!("{{ vow_alloc(sizeof({rt})) }}"));
        let mut init = vec![format!("{t}.ptr")];
        init.extend(vals);
        w!(self.out, "struct S{k} *s{k} = vow_alloc(sizeof *s{k});\n*s{k} = (struct S{k}){{ {} }};", init.join(", "));
        w!(self.out, "vow_start(&{t}.thread, spawn{k}, s{k});");
        t
    }
    fn loop_start(&mut self, head: &str) -> usize {
        self.n += 1;
        w!(self.out, "{head}");
        self.scopes.push(Scope { drops: vec![], is_loop: Some(self.n) });
        self.n
    }
    fn loop_end(&mut self, id: usize, body: &TExpr) {
        self.val(body);
        self.scopes.pop();
        w!(self.out, "next{id}:;\n}}\ndone{id}:;");
    }

    // ---- values ----

    fn arith(&mut self, op: Op, t: &Ty, a: &str, b: &str, span: Span) -> String {
        let sym = match op {
            Op::Add => "+", Op::Sub => "-", Op::Mul => "*", Op::Div => "/",
            Op::BitAnd => "&", Op::BitOr => "|", Op::BitXor => "^",
            Op::Eq => "==", Op::Ne => "!=", Op::Lt => "<", Op::Le => "<=", Op::Gt => ">", Op::Ge => ">=",
            _ => "",
        };
        if let (Ty::Int(_), Some(f)) = (t, match op {
            Op::Add => Some("add"), Op::Sub => Some("sub"), Op::Mul => Some("mul"), Op::Div => Some("div"),
            Op::Rem => Some("rem"), Op::Shl => Some("shl"), Op::Shr => Some("shr"),
            Op::WAdd => Some("wadd"), Op::WSub => Some("wsub"), Op::WMul => Some("wmul"),
            _ => None,
        }) {
            let at = if f.starts_with('w') { String::new() } else { format!(", {}", self.at(span)) };
            return format!("{f}_{t}({a}, {b}{at})");
        }
        format!("({a} {sym} {b})")
    }

    /// Emits code computing `e` and returns a C expression for it. Values that
    /// need freeing are returned as a temporary owned by the current scope; the
    /// caller must `consume` it when passing ownership on.
    fn val(&mut self, e: &TExpr) -> String {
        match &e.kind {
            T::Int(v) => match &e.ty {
                Ty::Int(k) if *v == k.range().0 && k.signed && k.bits == 64 => "INT64_MIN".into(),
                Ty::Int(k) if k.signed => format!("INT64_C({v})"),
                _ => format!("UINT64_C({v})"),
            },
            T::Float(v) if e.ty == Ty::F32 => format!("((float){v})"),
            T::Float(v) => format!("({v})"),
            T::Bool(v) => v.to_string(),
            T::Str(b) => {
                let v = format!("LIT({}, {})", c_str(b), b.len());
                self.temp(&Ty::Str, &v)
            }
            T::Local(_) | T::Field(..) | T::Index(..) | T::Deref(_) => {
                let p = self.prepare(e);
                let lv = self.finish(p);
                if let T::Local(l) = e.kind {
                    if self.c.is_copy(&e.ty) {
                        let x = &self.fns[self.f].locals[l];
                        if x.kind == LK::Owned && !x.mutable {
                            return lv;
                        }
                    } else {
                        let t = self.temp(&e.ty, &lv);
                        w!(self.out, "ZERO({lv});");
                        return t;
                    }
                }
                self.temp(&e.ty, &lv)
            }
            T::Interp(ps) => {
                let o = self.temp(&Ty::Str, "{0}");
                for p in ps {
                    match p {
                        TPart::Lit(b) => w!(self.out, "str_put(&{o}, {}, {});", c_str(b), b.len()),
                        TPart::Expr(e) => {
                            let p = self.prepare(e);
                            let lv = self.finish(p);
                            if e.ty == Ty::Str {
                                w!(self.out, "str_put(&{o}, {lv}.ptr, {lv}.len);");
                            } else {
                                let h = self.helper("show", &e.ty);
                                w!(self.out, "{h}(&{o}, &{lv});");
                            }
                        }
                    }
                }
                o
            }
            T::Neg(x) => {
                let v = self.val(x);
                let r = if x.ty.is_float() { format!("(-{v})") } else { self.arith(Op::Sub, &x.ty, "0", &v, e.span) };
                self.temp(&e.ty, &r)
            }
            T::Not(x) => format!("(!{})", self.val(x)),
            T::BitNot(x) => {
                let c = self.ty(&e.ty);
                format!("(({c})~{})", self.val(x))
            }
            T::Bin(op @ (Op::And | Op::Or), a, b) => {
                let v = self.val(a);
                let t = self.temp(&Ty::Bool, &v);
                w!(self.out, "if ({}{t})", if *op == Op::And { "" } else { "!" });
                self.enter();
                let v = self.val(b);
                w!(self.out, "{t} = {v};");
                self.exit();
                t
            }
            T::Bin(op, a, b) => {
                let m = if self.c.is_copy(&a.ty) { Mode::Own } else { Mode::Borrow };
                let v = self.args(&[(m, a), (m, b)]);
                let r = match (&a.ty, op) {
                    (Ty::Str, Op::Add) => format!("str_add(&{}, &{})", v[0], v[1]),
                    (Ty::Str, Op::Lt | Op::Le | Op::Gt | Op::Ge) => {
                        let c = format!("str_cmp(&{}, &{})", v[0], v[1]);
                        self.arith(*op, &Ty::Bool, &c, "0", e.span)
                    }
                    (Ty::Int(_) | Ty::Float | Ty::F32 | Ty::Bool | Ty::Ptr(_) | Ty::MutPtr(_) | Ty::CFn(_), _) => self.arith(*op, &a.ty, &v[0], &v[1], e.span),
                    _ => {
                        let (mut x, mut y) = (v[0].clone(), v[1].clone());
                        if m == Mode::Own {
                            x = self.temp(&a.ty, &x);
                            y = self.temp(&a.ty, &y);
                        }
                        let h = self.helper("eq", &a.ty);
                        format!("({}{h}(&{x}, &{y}))", if *op == Op::Ne { "!" } else { "" })
                    }
                };
                self.temp(&e.ty, &r)
            }
            T::Closure(c) => self.closure(c, e),
            T::Call(_, args) | T::Apply(args) => {
                let list: Vec<_> = args.iter().map(|(m, e)| (*m, e)).collect();
                let v = self.args(&list);
                let mut s = Vec::new();
                for ((m, _), v) in args.iter().zip(&v) {
                    if *m == Mode::Own {
                        self.consume(v);
                        s.push(v.clone());
                    } else {
                        s.push(format!("&{v}"));
                    }
                }
                let c = if let T::Call(id, _) = &e.kind {
                    format!("{}({})", self.fns[*id].cname, s.join(", "))
                } else {
                    let ret = self.ty(&e.ty);
                    let mut ps = vec!["void *".to_string()];
                    for (m, a) in &args[1..] {
                        let t = self.ty(&a.ty);
                        ps.push(match m {
                            Mode::Own => t,
                            Mode::Borrow => format!("const {t} *"),
                            Mode::Mut => format!("{t} *"),
                        });
                    }
                    s[0] = format!("{}.env", v[0]);
                    format!("(({ret} (*)({})){}.code)({})", ps.join(", "), v[0], s.join(", "))
                };
                if e.ty == Ty::Unit || e.ty == Ty::Never {
                    w!(self.out, "{c};");
                    return "0".into();
                }
                self.temp(&e.ty, &c)
            }
            T::FnPtr(id) => format!("((Raw){})", self.fns[*id].cname),
            T::CallPtr(f, args) => {
                let Ty::CFn(tys) = f.ty.clone() else { unreachable!() };
                let v = self.val(f);
                let v = self.temp(&f.ty, &v);
                let args: Vec<_> = args.iter().map(|a| self.val(a)).collect();
                let at = self.at(e.span);
                w!(self.out, "NOT_NULL({v}, {at});");
                let ts: Vec<_> = tys.iter().map(|t| self.ty(t)).collect();
                let (ret, ps) = ts.split_last().unwrap();
                let ret = if e.ty == Ty::Unit { "void" } else { ret };
                let c = format!("(({ret} (*)({})){v})({})", if ps.is_empty() { "void".into() } else { ps.join(", ") }, args.join(", "));
                if e.ty == Ty::Unit {
                    w!(self.out, "{c};");
                    return "0".into();
                }
                self.temp(&e.ty, &c)
            }
            T::Spawn(id, args) => self.spawn(*id, args, e),
            T::Make(i, fs) => {
                let vals: Vec<_> = fs.iter().map(|(j, e)| (*j, self.val(e))).collect();
                let is_enum = self.c.adt(&e.ty).is_enum;
                let inner: Vec<_> = vals.iter().map(|(j, v)| format!(".f{j} = {v}")).collect();
                let r = match (is_enum, inner.is_empty()) {
                    (true, true) => format!("{{ .tag = {i} }}"),
                    (true, false) => format!("{{ .tag = {i}, .v{i} = {{ {} }} }}", inner.join(", ")),
                    _ => format!("{{ {} }}", inner.join(", ")),
                };
                for (_, v) in &vals {
                    self.consume(v);
                }
                self.temp(&e.ty, &r)
            }
            T::List(xs) => {
                let vals: Vec<_> = xs.iter().map(|x| self.val(x)).collect();
                let t = self.temp(&e.ty, "{0}");
                if let Ty::Array(..) = e.ty {
                    for (i, v) in vals.iter().enumerate() {
                        w!(self.out, "{t}.a[{i}] = {v};");
                    }
                    return t;
                }
                if !vals.is_empty() {
                    let n = vals.len();
                    w!(self.out, "{t}.ptr = vow_alloc({n} * sizeof(*{t}.ptr)); {t}.len = {t}.cap = {n};");
                    for (i, v) in vals.iter().enumerate() {
                        self.consume(v);
                        w!(self.out, "{t}.ptr[{i}] = {v};");
                    }
                }
                t
            }
            T::If(c, a, b) => {
                let r = self.result_var(&e.ty);
                let v = self.val(c);
                w!(self.out, "if ({v})");
                self.branch(a, &r);
                if let Some(b) = b {
                    w!(self.out, "else");
                    self.branch(b, &r);
                }
                self.own(&r, &e.ty);
                r
            }
            T::Match(mode, x, arms) => {
                let r = self.result_var(&e.ty);
                self.enter();
                let subj = if *mode == Mode::Own {
                    let v = self.val(x);
                    if self.c.is_copy(&x.ty) { self.temp(&x.ty, &v) } else { v }
                } else {
                    let p = self.prepare(x);
                    let lv = self.finish(p);
                    let c = self.ty(&x.ty);
                    let t = self.fresh();
                    w!(self.out, "{c} *const {t} = ({c} *)&{lv};");
                    format!("(*{t})")
                };
                for (i, (p, a)) in arms.iter().enumerate() {
                    let (mut conds, mut binds) = (vec![], vec![]);
                    self.pattern(p, &subj, &mut conds, &mut binds);
                    let cond = if conds.is_empty() { "1".into() } else { conds.join(" && ") };
                    let last = i + 1 == arms.len();
                    w!(self.out, "{}{}", if i > 0 { "else " } else { "" }, if last { String::new() } else { format!("if ({cond})") });
                    self.enter();
                    for (l, lv) in binds {
                        let loc = self.fns[self.f].locals[l].clone();
                        let c = self.ty(&loc.ty);
                        if loc.kind == LK::Owned {
                            w!(self.out, "{c} x{l} = {lv};");
                            if !self.c.is_copy(&loc.ty) {
                                w!(self.out, "ZERO({lv});");
                            }
                            self.own(&format!("x{l}"), &loc.ty);
                        } else {
                            w!(self.out, "{c} *const x{l} = &{lv};");
                        }
                    }
                    self.branch(a, &r);
                    self.exit();
                }
                self.exit();
                self.own(&r, &e.ty);
                r
            }
            T::Block(ss, tail) => {
                let r = self.result_var(&e.ty);
                self.enter();
                for s in ss {
                    self.stmt(s);
                }
                if let Some(t) = tail {
                    let v = self.val(t);
                    self.store(&r, &v, &t.ty, &e.ty);
                }
                self.exit();
                self.own(&r, &e.ty);
                r
            }
            T::Cast(x, wrap) => {
                let v = self.val(x);
                let c = self.ty(&e.ty);
                let at = self.at(e.span);
                let r = match (&x.ty, &e.ty) {
                    (Ty::Int(_), Ty::Int(_)) if !wrap => format!("CAST({c}, ({}){v}, {at})", self.ty(&x.ty)),
                    (from, to) if to.raw().is_some_and(|t| *t != Ty::Unit) && from.raw() != to.raw() => {
                        let t = to.raw().unwrap().clone();
                        let t = self.ty(&t);
                        format!("vow_aligned((void *){v}, _Alignof({t}), {at})")
                    }
                    (t, Ty::Int(k)) if t.is_float() => {
                        let (lo, hi) = k.range();
                        format!("FCAST({c}, {v}, {lo}.0, {}.0, {at})", hi + 1)
                    }
                    _ => format!("({c}){v}"),
                };
                self.temp(&e.ty, &r)
            }
            T::Try(x) => {
                let v = self.val(x);
                let v = if self.c.is_copy(&x.ty) { self.temp(&x.ty, &v) } else { v };
                let opt = matches!(&x.ty, Ty::Adt(n, _) if n == "Option");
                let ret = self.ret.clone();
                let rc = self.ty(&ret);
                let good = if opt { 1 } else { 0 };
                w!(self.out, "if ({v}.tag != {good}) {{");
                // The failure moves into the return value; free the rest.
                let init = if opt { "{ .tag = 0 }".to_string() } else { format!("{{ .tag = 1, .v1 = {{ {v}.v1.f0 }} }}") };
                w!(self.out, "{rc} r_ = {init};\nZERO({v});");
                self.leave(0);
                w!(self.out, "return r_;\n}}");
                let t = self.temp(&e.ty, &format!("{v}.v{good}.f0"));
                self.consume(&v);
                t
            }
            T::Return(v) => {
                let r = match v {
                    Some(v) => {
                        let x = self.val(v);
                        self.consume(&x);
                        x
                    }
                    None => "0".into(),
                };
                self.leave(0);
                w!(self.out, "return {r};");
                "0".into()
            }
            T::Break | T::Continue => {
                let d = self.scopes.iter().rposition(|s| s.is_loop.is_some()).unwrap();
                let id = self.scopes[d].is_loop.unwrap();
                self.leave(d);
                w!(self.out, "goto {}{id};", if matches!(e.kind, T::Break) { "done" } else { "next" });
                "0".into()
            }
        }
    }

    /// A variable for the result of a branching expression.
    fn result_var(&mut self, t: &Ty) -> String {
        if matches!(t, Ty::Unit | Ty::Never) {
            return "0".into();
        }
        let r = self.fresh();
        let c = self.ty(t);
        w!(self.out, "{c} {r};");
        r
    }
    fn store(&mut self, r: &str, v: &str, from: &Ty, to: &Ty) {
        if *from != Ty::Never && !matches!(to, Ty::Unit | Ty::Never) {
            self.consume(v);
            w!(self.out, "{r} = {v};");
        }
    }
    fn branch(&mut self, e: &TExpr, r: &str) {
        self.enter();
        let v = self.val(e);
        if r != "0" {
            self.store(r, &v, &e.ty, if e.ty == Ty::Never { &Ty::Never } else { &e.ty });
        }
        self.exit();
    }

    fn pattern(&mut self, p: &TPat, lv: &str, conds: &mut Vec<String>, binds: &mut Vec<(usize, String)>) {
        match p {
            TPat::Wild => {}
            TPat::Bind(l) => binds.push((*l, lv.into())),
            TPat::Int(v) if *v == i64::MIN as i128 => conds.push(format!("{lv} == INT64_MIN")),
            TPat::Int(v) if *v > i64::MAX as i128 => conds.push(format!("{lv} == UINT64_C({v})")),
            TPat::Int(v) => conds.push(format!("{lv} == {v}")),
            TPat::Bool(b) => conds.push(format!("{lv} == {b}")),
            TPat::Str(s) => conds.push(format!("({lv}.len == {} && !memcmp({lv}.ptr, {}, {}))", s.len(), c_str(s), s.len())),
            TPat::Variant(i, sub, ty) => {
                if self.c.adt(ty).variants.len() > 1 {
                    conds.push(format!("{lv}.tag == {i}"));
                }
                for (j, s) in sub.iter().enumerate() {
                    self.pattern(s, &format!("{lv}.v{i}.f{j}"), conds, binds);
                }
            }
        }
    }
}
