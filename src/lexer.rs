//! Source text -> tokens. Newlines are recorded on the following token.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Span {
    pub file: usize,
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn to(self, o: Span) -> Span {
        Span { file: self.file, start: self.start, end: o.end.max(self.end) }
    }
}

#[derive(Debug, Clone)]
pub struct Diag {
    pub span: Span,
    pub msg: String,
    pub help: Option<String>,
}

pub type Res<T> = Result<T, Diag>;

pub fn err<T>(span: Span, msg: impl Into<String>) -> Res<T> {
    Err(Diag { span, msg: msg.into(), help: None })
}

pub fn err_help<T>(span: Span, msg: impl Into<String>, help: impl Into<String>) -> Res<T> {
    Err(Diag { span, msg: msg.into(), help: Some(help.into()) })
}

#[derive(Clone, Debug, PartialEq)]
pub enum StrTok {
    Lit(Vec<u8>),
    /// Byte range of an interpolated expression.
    Code(usize, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(i128),
    /// Source text, so that no compiler ever rounds it differently.
    Float(String),
    Str(Vec<StrTok>),
    Byte(u8),
    P(&'static str),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
    pub nl: bool,
}

// `>>` is deliberately absent so that `List<List<Int>>` parses; see the parser.
const PUNCT: &[&str] = &[
    "+%", "-%", "*%", "...", "..", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "<<", "+=", "-=", "*=",
    "/=", "%=", "+", "-", "*", "/", "%", "=", "<", ">", "!", "~", "&", "|", "^", "(", ")", "[", "]",
    "{", "}", ",", ":", ";", ".", "?",
];

fn escape(s: &[u8], i: &mut usize, sp: Span) -> Res<u8> {
    let c = s.get(*i).copied().unwrap_or(0);
    *i += 1;
    Ok(match c {
        b'n' => b'\n',
        b't' => b'\t',
        b'r' => b'\r',
        b'0' => 0,
        b'\\' | b'"' | b'\'' | b'{' | b'}' => c,
        _ => return err_help(sp, "unknown escape sequence", "valid escapes: \\n \\t \\r \\0 \\\\ \\\" \\' \\{ \\}"),
    })
}

/// Skips a nested string literal starting at the opening quote.
fn skip_string(s: &[u8], mut i: usize, end: usize) -> usize {
    i += 1;
    while i < end && s[i] != b'"' {
        i += if s[i] == b'\\' { 2 } else { 1 };
    }
    i + 1
}

pub fn lex(src: &str, file: usize, start: usize, end: usize) -> Res<Vec<Token>> {
    let s = src.as_bytes();
    let mut i = start;
    let mut out = Vec::new();
    let mut nl = false;
    let sp = |a: usize, b: usize| Span { file, start: a, end: b };
    while i < end {
        let c = s[i];
        let b = i;
        if c == b'\n' {
            nl = true;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'/' && i + 1 < end && s[i + 1] == b'/' {
            while i < end && s[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let tok = if c.is_ascii_alphabetic() || c == b'_' {
            while i < end && (s[i].is_ascii_alphanumeric() || s[i] == b'_') {
                i += 1;
            }
            Tok::Ident(src[b..i].to_string())
        } else if c.is_ascii_digit() {
            let radix = match s.get(i + 1) {
                Some(b'x') if c == b'0' => 16,
                Some(b'b') if c == b'0' => 2,
                _ => 10,
            };
            if radix != 10 {
                i += 2;
                while i < end && (s[i].is_ascii_alphanumeric() || s[i] == b'_') {
                    i += 1;
                }
                let t = src[b + 2..i].replace('_', "");
                match i128::from_str_radix(&t, radix) {
                    Ok(v) => Tok::Int(v),
                    Err(_) => return err(sp(b, i), "invalid number"),
                }
            } else {
                let mut float = false;
                while i < end {
                    let d = s[i];
                    let next_digit = i + 1 < end && s[i + 1].is_ascii_digit();
                    if d.is_ascii_digit() || d == b'_' {
                        i += 1;
                    } else if d == b'.' && next_digit && !float {
                        float = true;
                        i += 1;
                    } else if d == b'e' && (next_digit || (i + 2 < end && s[i + 1] == b'-' && s[i + 2].is_ascii_digit())) {
                        float = true;
                        i += 2;
                    } else {
                        break;
                    }
                }
                let t = src[b..i].replace('_', "");
                let bad = || Diag { span: sp(b, i), msg: "invalid number".into(), help: None };
                if float {
                    t.parse::<f64>().map_err(|_| bad())?;
                    Tok::Float(t)
                } else {
                    Tok::Int(t.parse().map_err(|_| bad())?)
                }
            }
        } else if c == b'\'' {
            i += 1;
            let v = if s.get(i) == Some(&b'\\') {
                i += 1;
                escape(s, &mut i, sp(b, b + 2))?
            } else {
                i += 1;
                *s.get(i - 1).unwrap_or(&0)
            };
            if s.get(i) != Some(&b'\'') || v >= 128 {
                return err_help(sp(b, i.min(end)), "a byte literal holds exactly one ASCII character", "use \"...\" for text");
            }
            i += 1;
            Tok::Byte(v)
        } else if c == b'"' {
            i += 1;
            let mut parts = Vec::new();
            let mut lit = Vec::new();
            loop {
                if i >= end || s[i] == b'\n' {
                    return err(sp(b, i), "this string is never closed");
                }
                match s[i] {
                    b'"' => {
                        i += 1;
                        break;
                    }
                    b'\\' => {
                        i += 1;
                        let here = sp(i - 1, (i + 1).min(end));
                        let v = escape(s, &mut i, here)?;
                        lit.push(v);
                    }
                    b'{' => {
                        let open = i + 1;
                        let mut depth = 1;
                        i += 1;
                        while i < end && depth > 0 && s[i] != b'\n' {
                            match s[i] {
                                b'{' => depth += 1,
                                b'}' => depth -= 1,
                                b'"' => {
                                    i = skip_string(s, i, end);
                                    continue;
                                }
                                _ => {}
                            }
                            i += 1;
                        }
                        if depth > 0 {
                            return err_help(sp(open - 1, open), "this `{` is never closed", "write `\\{` for a literal brace");
                        }
                        if !lit.is_empty() {
                            parts.push(StrTok::Lit(std::mem::take(&mut lit)));
                        }
                        parts.push(StrTok::Code(open, i - 1));
                    }
                    ch => {
                        lit.push(ch);
                        i += 1;
                    }
                }
            }
            if !lit.is_empty() || parts.is_empty() {
                parts.push(StrTok::Lit(lit));
            }
            Tok::Str(parts)
        } else {
            match PUNCT.iter().find(|p| s[i..end].starts_with(p.as_bytes())) {
                Some(p) => {
                    i += p.len();
                    Tok::P(p)
                }
                None => return err(sp(b, b + 1), "unexpected character"),
            }
        };
        out.push(Token { tok, span: sp(b, i), nl });
        nl = false;
    }
    out.push(Token { tok: Tok::Eof, span: sp(end, end), nl: true });
    Ok(out)
}
