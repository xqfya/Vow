//! Ownership checking.
//!
//! References are never values in Vow: they exist only as parameters, loop
//! variables and match bindings. That keeps every borrow inside a visible
//! scope, so no lifetime annotations are needed. This pass rejects:
//!   - using a value after it moved,
//!   - moving out of something that is only borrowed,
//!   - changing something while it is borrowed elsewhere,
//!   - changing something that was not declared mutable.

use crate::ast::*;
use crate::check::*;
use crate::lexer::*;
use std::collections::BTreeSet;

/// A variable plus the fields leading to a place; stops at the first index or
/// dereference, which makes it conservative.
#[derive(Clone, Debug, PartialEq)]
struct Path {
    root: usize,
    fields: Vec<usize>,
}

fn overlap(a: &Path, b: &Path) -> bool {
    a.root == b.root && a.fields.iter().zip(&b.fields).all(|(x, y)| x == y)
}

/// Moved variables; `None` means this point is unreachable.
type State = Option<BTreeSet<usize>>;

fn join(a: State, b: State) -> State {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.union(&b).copied().collect()),
        (a, b) => a.or(b),
    }
}

/// A closure whose body is being checked, and the outer places it has used.
struct Inside {
    first: usize,
    mode: Mode,
    used: Vec<(Path, bool)>,
}

pub struct Borrow<'a> {
    c: &'a mut Checker,
    locals: &'a [Local],
    st: State,
    /// Places in use by an enclosing loop or match; `true` means exclusively.
    locks: Vec<(Path, bool)>,
    /// Per loop: moved set at entry, joined state at `break`, and the first
    /// local id that belongs to the loop itself (ids follow source order).
    loops: Vec<(BTreeSet<usize>, State, usize)>,
    /// Locals below this id belong to code outside the current parallel loop.
    outside: usize,
    closures: Vec<Inside>,
    /// What each lent closure uses, by its first local.
    uses: Vec<(usize, Vec<(Path, bool)>)>,
    /// One past the highest local id declared so far.
    seen: usize,
}

pub fn check(c: &mut Checker, f: &TFn) -> Res<()> {
    let mut b = Borrow { c, locals: &f.locals, st: Some(BTreeSet::new()), locks: vec![], loops: vec![], outside: 0, closures: vec![], uses: vec![], seen: f.params.len() };
    for e in &f.requires {
        b.value(e)?;
    }
    if let Some(e) = &f.body {
        b.value(e)?;
    }
    // Owned parameters are gone by the time `ensures` runs.
    let mut gone = BTreeSet::new();
    for p in &f.params {
        if f.locals[*p].kind == LK::Owned && !b.c.is_copy(&f.locals[*p].ty) {
            gone.insert(*p);
        }
    }
    b.st = Some(gone);
    for e in &f.ensures {
        b.value(e)?;
    }
    Ok(())
}

impl Borrow<'_> {
    fn path(&self, e: &TExpr) -> Option<Path> {
        match &e.kind {
            T::Local(l) => Some(Path { root: *l, fields: vec![] }),
            T::Field(x, i) => {
                let mut p = self.path(x)?;
                if !self.through_pointer(x) {
                    p.fields.push(*i);
                }
                Some(p)
            }
            T::Deref(x) if x.ty.raw().is_some() => None,
            T::Index(x, _) | T::Deref(x) => self.path(x),
            _ => None,
        }
    }
    fn through_pointer(&self, e: &TExpr) -> bool {
        match &e.kind {
            T::Field(x, _) => self.through_pointer(x),
            T::Index(..) | T::Deref(_) => true,
            _ => false,
        }
    }

    /// Phase 1 for a place: evaluate its indices and any temporary base.
    fn prepare(&mut self, e: &TExpr) -> Res<()> {
        match &e.kind {
            T::Local(_) => Ok(()),
            T::Deref(x) if x.ty.raw().is_some() => self.value(x),
            T::Field(x, _) | T::Deref(x) => self.prepare(x),
            T::Index(x, i) => {
                self.prepare(x)?;
                self.value(i)
            }
            _ => self.value(e),
        }
    }

    /// Phase 2: actually touch the place.
    fn access(&mut self, e: &TExpr, write: bool, whole: bool) -> Res<()> {
        let mut at = e;
        while let T::Field(x, _) | T::Index(x, _) | T::Deref(x) = &at.kind {
            if write && matches!(x.ty, Ty::Ptr(_)) && matches!(at.kind, T::Deref(_)) {
                return err_help(e.span, format!("a `{}` is only for reading", x.ty), "changing what it points to needs a `MutPtr`");
            }
            if x.ty.raw().is_some() {
                break;
            }
            at = x;
        }
        self.touch(e, write, whole)?;
        match self.path(e) {
            Some(p) if write => self.can_write(p.root, e.span),
            _ => Ok(()),
        }
    }
    /// Checks that a place is intact and not in conflicting use.
    fn touch(&mut self, e: &TExpr, write: bool, whole: bool) -> Res<()> {
        let Some(p) = self.path(e) else { return Ok(()) };
        let l = &self.locals[p.root];
        if let Some(m) = &self.st {
            if m.contains(&p.root) && !(whole && matches!(e.kind, T::Local(_))) {
                return err_help(e.span, format!("`{}` was moved, so it cannot be used here", l.name), format!("pass `{}.clone()` earlier if you need to keep it", l.name));
            }
        }
        for c in &mut self.closures {
            if p.root < c.first {
                if write && c.mode != Mode::Mut {
                    return err_help(e.span, format!("`{}` belongs to the code around this function, which may only read it", l.name), "if the function is passed as `edit`, write `edit |...|`; otherwise return the new value");
                }
                if !c.used.contains(&(p.clone(), write)) {
                    c.used.push((p.clone(), write));
                }
            }
        }
        if write && p.root < self.outside {
            return err_help(
                e.span,
                format!("`{}` is shared by every iteration of this parallel loop, so none may change it or take it", l.name),
                "change the loop's own item with `for x in parallel edit`, or send values through a `Channel`",
            );
        }
        for (q, excl) in &self.locks {
            if overlap(&p, q) && (write || *excl) {
                return err_help(
                    e.span,
                    format!("`{}` is in use by an enclosing `for` or `when`, so it cannot be {} here", l.name, if write { "changed" } else { "used" }),
                    "finish the loop or match first, or work on a `.clone()`",
                );
            }
        }
        Ok(())
    }
    fn can_write(&self, root: usize, span: Span) -> Res<()> {
        let l = &self.locals[root];
        match l.kind {
            LK::RefMut => Ok(()),
            LK::Owned if l.mutable => Ok(()),
            LK::Owned => err_help(span, format!("`{}` cannot be changed", l.name), format!("declare it with `var {}`", l.name)),
            LK::Ref => err_help(span, format!("`{}` is only borrowed, so it cannot be changed", l.name), "take it as `edit` (parameter, `for x in edit`, or `when edit`)"),
        }
    }

    /// Evaluates `e` and takes ownership of the result.
    fn value(&mut self, e: &TExpr) -> Res<()> {
        if !is_place(e) {
            return self.rvalue(e);
        }
        self.prepare(e)?;
        self.access(e, false, false)?;
        if self.c.is_copy(&e.ty) {
            return Ok(());
        }
        let T::Local(l) = e.kind else {
            return err_help(e.span, format!("cannot move a `{}` out of the value that holds it", e.ty), "copy it with `.clone()`, or swap something in with `replace(edit place, new)`");
        };
        if self.locals[l].kind != LK::Owned {
            return err_help(e.span, format!("`{}` is only borrowed, so it cannot be given away", self.locals[l].name), "copy it with `.clone()`, or take the parameter as `take`");
        }
        if self.closures.iter().any(|c| l < c.first) {
            return err_help(e.span, format!("`{}` belongs to the code around this function, which may run many times and cannot give it away", self.locals[l].name), "copy it with `.clone()`");
        }
        self.touch(e, true, false)?;
        if let Some(m) = &mut self.st {
            m.insert(l);
        }
        Ok(())
    }

    /// Evaluates arguments in order, then borrows all places together.
    fn args(&mut self, args: &[(Mode, &TExpr)]) -> Res<()> {
        for (m, e) in args {
            if *m == Mode::Own {
                self.value(e)?;
            } else {
                self.prepare(e)?;
            }
        }
        let mut held: Vec<(Path, bool)> = Vec::new();
        for (m, e) in args {
            if *m == Mode::Own {
                continue;
            }
            let w = *m == Mode::Mut;
            self.access(e, w, false)?;
            let mut uses: Vec<_> = self.path(e).map(|p| (p, w)).into_iter().collect();
            if let T::Closure(c) = &e.kind {
                uses = self.uses.iter().rev().find(|u| u.0 == c.first).map(|u| u.1.clone()).unwrap_or_default();
                // A later argument may have moved something it needs.
                if let Some(l) = uses.iter().map(|u| u.0.root).find(|l| self.st.as_ref().is_some_and(|m| m.contains(l))) {
                    return err_help(e.span, format!("`{}` was moved, so it cannot be used here", self.locals[l].name), format!("pass `{}.clone()` earlier if you need to keep it", self.locals[l].name));
                }
            }
            let own = held.len();
            for (p, w) in uses {
                if held[..own].iter().any(|(q, x)| overlap(&p, q) && (w || *x)) {
                    return err_help(e.span, format!("`{}` is being changed and used by the same call", self.locals[p.root].name), "pass a `.clone()` for one of them");
                }
                held.push((p, w));
            }
        }
        Ok(())
    }

    fn closure(&mut self, c: &Closure, e: &TExpr) -> Res<()> {
        let st = self.st.clone();
        let loops = std::mem::take(&mut self.loops);
        self.closures.push(Inside { first: c.first, mode: c.mode, used: vec![] });
        self.seen = self.seen.max(c.end);
        self.value(&c.body)?;
        let used = self.closures.pop().unwrap().used;
        self.loops = loops;
        self.st = st;
        if c.mode == Mode::Own {
            for l in &c.caps {
                self.value(&TExpr { kind: T::Local(*l), ty: self.locals[*l].ty.clone(), span: e.span })?;
            }
        } else {
            self.uses.push((c.first, used));
        }
        Ok(())
    }

    /// `vars` is the loop's first variable and one past its last.
    fn body(&mut self, b: &TExpr, forever: bool, vars: (usize, usize), par: bool) -> Res<()> {
        let old = self.outside;
        if par {
            self.outside = vars.0;
        }
        self.body_inner(b, forever, vars.1)?;
        self.outside = old;
        Ok(())
    }
    fn body_inner(&mut self, b: &TExpr, forever: bool, end: usize) -> Res<()> {
        let after_cond = self.st.clone();
        self.loops.push((after_cond.clone().unwrap_or_default(), None, self.seen));
        self.seen = self.seen.max(end);
        self.value(b)?;
        self.back_edge(b.span)?;
        let (_, brk, _) = self.loops.pop().unwrap();
        self.st = join(brk, if forever { None } else { after_cond });
        Ok(())
    }
    fn back_edge(&self, span: Span) -> Res<()> {
        let (entry, _, first) = self.loops.last().unwrap();
        if let Some(m) = &self.st {
            // Variables declared inside the loop are fresh every time round.
            if let Some(l) = m.difference(entry).find(|l| *l < first) {
                let n = &self.locals[*l].name;
                return err_help(span, format!("`{n}` is moved in this loop, so the next round could not use it"), format!("move `{n}.clone()`, or give `{n}` a new value before the round ends"));
            }
        }
        Ok(())
    }
    fn declare(&mut self, l: usize) {
        self.seen = self.seen.max(l + 1);
    }
    fn declare_pat(&mut self, p: &TPat) {
        match p {
            TPat::Bind(l) => self.declare(*l),
            TPat::Variant(_, ps, _) => ps.iter().for_each(|p| self.declare_pat(p)),
            _ => {}
        }
    }

    fn stmt(&mut self, s: &TStmt) -> Res<()> {
        match s {
            TStmt::Let(l, e) => {
                self.value(e)?;
                self.declare(*l);
                Ok(())
            }
            TStmt::Expr(e) => self.discard(e),
            TStmt::Assign(p, op, v, _) => {
                if op.is_some() && p.ty == Ty::Str {
                    return self.args(&[(Mode::Borrow, v), (Mode::Mut, p)]);
                }
                self.value(v)?;
                self.prepare(p)?;
                self.access(p, true, op.is_none())?;
                if let (T::Local(l), Some(m)) = (&p.kind, &mut self.st) {
                    m.remove(l);
                }
                Ok(())
            }
            TStmt::While(c, b) => {
                let entry = self.st.clone().unwrap_or_default();
                self.value(c)?;
                if let Some(m) = &self.st {
                    if let Some(l) = m.difference(&entry).next() {
                        return err(c.span, format!("`{}` is moved by this condition, so it could not be checked again", self.locals[*l].name));
                    }
                }
                self.body(b, matches!(c.kind, T::Bool(true)), (0, 0), false)
            }
            TStmt::Range(l, a, z, b, par) => {
                self.value(a)?;
                self.value(z)?;
                self.body(b, false, (*l, l + 1), *par)
            }
            TStmt::Each(ix, l, mode, xs, b, par) => {
                let n = self.locks.len();
                self.lock(xs, *mode)?;
                self.body(b, false, (ix.unwrap_or(*l), l + 1), *par)?;
                self.locks.truncate(n);
                Ok(())
            }
        }
    }
    /// Borrows `e` for a whole scope.
    fn lock(&mut self, e: &TExpr, mode: Mode) -> Res<()> {
        self.prepare(e)?;
        self.access(e, mode == Mode::Mut, false)?;
        if let Some(p) = self.path(e) {
            self.locks.push((p, mode == Mode::Mut));
        }
        Ok(())
    }
    /// Evaluates an expression statement; a bare place is only looked at.
    fn discard(&mut self, e: &TExpr) -> Res<()> {
        if is_place(e) {
            self.prepare(e)?;
            self.access(e, false, false)
        } else {
            self.rvalue(e)
        }
    }

    fn rvalue(&mut self, e: &TExpr) -> Res<()> {
        match &e.kind {
            T::Int(_) | T::Float(_) | T::Bool(_) | T::Str(_) | T::FnPtr(_) => Ok(()),
            T::CallPtr(f, args) => {
                self.value(f)?;
                args.iter().try_for_each(|e| self.value(e))
            }
            T::Local(_) | T::Field(..) | T::Index(..) | T::Deref(_) => self.value(e),
            T::Interp(ps) => {
                for p in ps {
                    if let TPart::Expr(e) = p {
                        self.args(&[(Mode::Borrow, e)])?;
                    }
                }
                Ok(())
            }
            T::Neg(x) | T::Not(x) | T::BitNot(x) | T::Cast(x, _) | T::Try(x) => self.value(x),
            T::Bin(Op::And | Op::Or, a, b) => {
                self.value(a)?;
                let s = self.st.clone();
                self.value(b)?;
                self.st = join(self.st.take(), s);
                Ok(())
            }
            T::Bin(_, a, b) => {
                let m = if self.c.is_copy(&a.ty) { Mode::Own } else { Mode::Borrow };
                self.args(&[(m, a), (m, b)])
            }
            T::Closure(c) => self.closure(c, e),
            T::Call(_, args) | T::Apply(args) => {
                let v: Vec<_> = args.iter().map(|(m, e)| (*m, e)).collect();
                self.args(&v)?;
                if e.ty == Ty::Never {
                    self.st = None;
                }
                Ok(())
            }
            T::Spawn(_, args) => args.iter().try_for_each(|(_, e)| self.value(e)),
            T::Make(_, fs) => fs.iter().try_for_each(|(_, e)| self.value(e)),
            T::List(xs) => xs.iter().try_for_each(|e| self.value(e)),
            T::If(c, t, f) => {
                self.value(c)?;
                let s = self.st.clone();
                self.value(t)?;
                let after = std::mem::replace(&mut self.st, s);
                if let Some(f) = f {
                    self.value(f)?;
                }
                self.st = join(self.st.take(), after);
                Ok(())
            }
            T::Match(mode, x, arms) => {
                let n = self.locks.len();
                if *mode == Mode::Own {
                    self.value(x)?;
                } else {
                    self.lock(x, *mode)?;
                }
                let s = self.st.clone();
                let mut out = None;
                for (p, a) in arms {
                    self.st = s.clone();
                    self.declare_pat(p);
                    self.value(a)?;
                    out = join(out, self.st.take());
                }
                self.st = out;
                self.locks.truncate(n);
                Ok(())
            }
            T::Block(ss, t) => {
                ss.iter().try_for_each(|s| self.stmt(s))?;
                t.as_ref().map_or(Ok(()), |t| self.value(t))
            }
            T::Return(v) => {
                if let Some(v) = v {
                    self.value(v)?;
                }
                self.st = None;
                Ok(())
            }
            T::Break => {
                let s = self.st.take();
                let l = self.loops.last_mut().unwrap();
                l.1 = join(l.1.take(), s);
                Ok(())
            }
            T::Continue => {
                self.back_edge(e.span)?;
                self.st = None;
                Ok(())
            }
        }
    }
}
