//! `proc_macro`: the token streams that procedural macros work on.
//!
//! A macro runs inside the compiler's process. Token streams are ordinary values of the macro's
//! library; only spans, parsing and diagnostics ask the compiler, through [`host`].

use std::error::Error;
use std::ffi::CStr;
use std::fmt;
use std::marker::PhantomData;
use std::ops::{Bound, Range, RangeBounds};
use std::path::PathBuf;
use std::rc::Rc;
use std::str::FromStr;

mod diagnostic;
#[doc(hidden)]
pub mod host;
mod print;
pub mod token_stream;
mod to_tokens;
pub mod tracked;

pub use diagnostic::{Diagnostic, Level, MultiSpan};
pub use to_tokens::ToTokens;

/// Whether the code runs inside of a procedural macro.
pub fn is_available() -> bool {
    host::is_connected()
}

/// What a tree was in the compiler. Only a tree that no macro has taken out of its stream knows.
#[derive(Clone)]
#[doc(hidden)]
pub enum Source {
    Unknown,
    /// The first tree of the attribute that this documentation comment stands for.
    Doc(Rc<str>),
    /// A part of the input that `macro_rules!` has parsed as a whole.
    Fragment(u32),
}

/// A tree with whether the token after it follows without a space.
#[derive(Clone)]
#[doc(hidden)]
pub struct Tree {
    pub tt: TokenTree,
    pub glued: bool,
    pub source: Source,
}

/// A sequence of token trees.
#[derive(Clone, Default)]
pub struct TokenStream(pub(crate) Rc<Vec<Tree>>);

/// An error of [`TokenStream::from_str`] or [`Literal::from_str`].
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct LexError {
    message: String,
}

impl LexError {
    pub(crate) fn new(message: String) -> LexError {
        LexError { message }
    }
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for LexError {}

/// An error of [`TokenStream::expand_expr`].
#[non_exhaustive]
#[derive(Debug)]
pub struct ExpandError;

impl fmt::Display for ExpandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("macro expansion failed")
    }
}

impl Error for ExpandError {}

impl TokenStream {
    pub fn new() -> TokenStream {
        TokenStream(Rc::new(Vec::new()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Expands the macros of the stream, which has to be a literal expression afterwards.
    pub fn expand_expr(&self) -> Result<TokenStream, ExpandError> {
        host::expand_expr(self).ok_or(ExpandError)
    }

    pub(crate) fn from_trees(trees: Vec<Tree>) -> TokenStream {
        TokenStream(Rc::new(trees))
    }

    pub(crate) fn trees_mut(&mut self) -> &mut Vec<Tree> {
        Rc::make_mut(&mut self.0)
    }
}

impl FromStr for TokenStream {
    type Err = LexError;
    fn from_str(src: &str) -> Result<TokenStream, LexError> {
        host::parse(src)
    }
}

impl fmt::Display for TokenStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&print::text_of(self))
    }
}

impl fmt::Debug for TokenStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TokenStream ")?;
        f.debug_list().entries(self.clone()).finish()
    }
}

impl From<TokenTree> for TokenStream {
    fn from(tt: TokenTree) -> TokenStream {
        TokenStream::from_trees(vec![Tree { tt, glued: false, source: Source::Unknown }])
    }
}

impl FromIterator<TokenTree> for TokenStream {
    fn from_iter<I: IntoIterator<Item = TokenTree>>(trees: I) -> TokenStream {
        TokenStream::from_trees(trees.into_iter().map(|tt| Tree { tt, glued: false, source: Source::Unknown }).collect())
    }
}

impl FromIterator<TokenStream> for TokenStream {
    fn from_iter<I: IntoIterator<Item = TokenStream>>(streams: I) -> TokenStream {
        let mut out = TokenStream::new();
        out.extend(streams);
        out
    }
}

impl Extend<TokenTree> for TokenStream {
    fn extend<I: IntoIterator<Item = TokenTree>>(&mut self, trees: I) {
        self.trees_mut().extend(trees.into_iter().map(|tt| Tree { tt, glued: false, source: Source::Unknown }));
    }
}

impl Extend<TokenStream> for TokenStream {
    fn extend<I: IntoIterator<Item = TokenStream>>(&mut self, streams: I) {
        for s in streams {
            if self.is_empty() {
                *self = s;
            } else {
                self.trees_mut().extend(s.0.iter().cloned());
            }
        }
    }
}

macro_rules! extend_items {
    ($($item:ident)*) => {$(
        impl Extend<$item> for TokenStream {
            fn extend<I: IntoIterator<Item = $item>>(&mut self, items: I) {
                self.extend(items.into_iter().map(TokenTree::$item));
            }
        }
    )*};
}
extend_items!(Group Literal Punct Ident);

/// A place in the source with the names it sees.
#[derive(Copy, Clone)]
pub struct Span {
    pub(crate) id: u32,
    _here: PhantomData<*const ()>,
}

impl Span {
    pub(crate) const fn from_id(id: u32) -> Span {
        Span { id, _here: PhantomData }
    }

    pub fn call_site() -> Span {
        Span::from_id(host::CALL_SITE)
    }

    pub fn mixed_site() -> Span {
        Span::from_id(host::MIXED_SITE)
    }

    pub fn def_site() -> Span {
        Span::from_id(host::DEF_SITE)
    }

    pub fn resolved_at(&self, other: Span) -> Span {
        host::span_pair(b'r', *self, other).unwrap_or(*self)
    }

    pub fn located_at(&self, other: Span) -> Span {
        other.resolved_at(*self)
    }

    pub fn join(&self, other: Span) -> Option<Span> {
        host::span_pair(b'j', *self, other)
    }

    /// The place of the macro call that made the token, if there is one.
    pub fn parent(&self) -> Option<Span> {
        host::span_part(b'p', *self)
    }

    pub fn source(&self) -> Span {
        host::span_part(b'o', *self).unwrap_or(*self)
    }

    pub fn start(&self) -> Span {
        host::span_part(b's', *self).unwrap_or(*self)
    }

    pub fn end(&self) -> Span {
        host::span_part(b'e', *self).unwrap_or(*self)
    }

    pub fn eq(&self, other: &Span) -> bool {
        self.id == other.id || host::span_pair(b'=', *self, *other).is_some()
    }

    pub fn byte_range(&self) -> Range<usize> {
        let at = host::span_place(*self);
        at.byte_start..at.byte_end
    }

    pub fn line(&self) -> usize {
        host::span_place(*self).line
    }

    pub fn column(&self) -> usize {
        host::span_place(*self).column
    }

    pub fn file(&self) -> String {
        host::span_text(b'f', *self).unwrap_or_default()
    }

    pub fn local_file(&self) -> Option<PathBuf> {
        host::span_text(b'l', *self).map(PathBuf::from)
    }

    pub fn source_text(&self) -> Option<String> {
        host::span_text(b't', *self)
    }

    pub fn error<T: Into<String>>(self, message: T) -> Diagnostic {
        Diagnostic::spanned(self, Level::Error, message)
    }

    pub fn warning<T: Into<String>>(self, message: T) -> Diagnostic {
        Diagnostic::spanned(self, Level::Warning, message)
    }

    pub fn note<T: Into<String>>(self, message: T) -> Diagnostic {
        Diagnostic::spanned(self, Level::Note, message)
    }

    pub fn help<T: Into<String>>(self, message: T) -> Diagnostic {
        Diagnostic::spanned(self, Level::Help, message)
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let r = self.byte_range();
        write!(f, "#0 bytes({}..{})", r.start, r.end)
    }
}

#[derive(Clone)]
pub enum TokenTree {
    Group(Group),
    Ident(Ident),
    Punct(Punct),
    Literal(Literal),
}

impl TokenTree {
    pub fn span(&self) -> Span {
        match self {
            TokenTree::Group(t) => t.span(),
            TokenTree::Ident(t) => t.span(),
            TokenTree::Punct(t) => t.span(),
            TokenTree::Literal(t) => t.span(),
        }
    }

    /// Sets the span of the tree itself; what is inside of a group keeps its spans.
    pub fn set_span(&mut self, span: Span) {
        match self {
            TokenTree::Group(t) => t.set_span(span),
            TokenTree::Ident(t) => t.set_span(span),
            TokenTree::Punct(t) => t.set_span(span),
            TokenTree::Literal(t) => t.set_span(span),
        }
    }
}

impl fmt::Debug for TokenTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenTree::Group(t) => t.fmt(f),
            TokenTree::Ident(t) => t.fmt(f),
            TokenTree::Punct(t) => t.fmt(f),
            TokenTree::Literal(t) => t.fmt(f),
        }
    }
}

impl fmt::Display for TokenTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenTree::Group(t) => fmt::Display::fmt(t, f),
            TokenTree::Ident(t) => fmt::Display::fmt(t, f),
            TokenTree::Punct(t) => fmt::Display::fmt(t, f),
            TokenTree::Literal(t) => fmt::Display::fmt(t, f),
        }
    }
}

impl From<Group> for TokenTree {
    fn from(t: Group) -> TokenTree {
        TokenTree::Group(t)
    }
}

impl From<Ident> for TokenTree {
    fn from(t: Ident) -> TokenTree {
        TokenTree::Ident(t)
    }
}

impl From<Punct> for TokenTree {
    fn from(t: Punct) -> TokenTree {
        TokenTree::Punct(t)
    }
}

impl From<Literal> for TokenTree {
    fn from(t: Literal) -> TokenTree {
        TokenTree::Literal(t)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Delimiter {
    Parenthesis,
    Brace,
    Bracket,
    None,
}

/// A stream between delimiters.
#[derive(Clone)]
pub struct Group {
    pub(crate) delimiter: Delimiter,
    pub(crate) stream: TokenStream,
    pub(crate) open: Span,
    pub(crate) close: Span,
    pub(crate) entire: Span,
}

impl Group {
    pub fn new(delimiter: Delimiter, stream: TokenStream) -> Group {
        let here = Span::call_site();
        Group { delimiter, stream, open: here, close: here, entire: here }
    }

    pub fn delimiter(&self) -> Delimiter {
        self.delimiter
    }

    pub fn stream(&self) -> TokenStream {
        self.stream.clone()
    }

    pub fn span(&self) -> Span {
        self.entire
    }

    pub fn span_open(&self) -> Span {
        self.open
    }

    pub fn span_close(&self) -> Span {
        self.close
    }

    pub fn set_span(&mut self, span: Span) {
        self.open = span;
        self.close = span;
        self.entire = span;
    }
}

impl fmt::Display for Group {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&TokenStream::from(TokenTree::Group(self.clone())), f)
    }
}

impl fmt::Debug for Group {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Group")
            .field("delimiter", &self.delimiter)
            .field("stream", &self.stream)
            .field("span", &self.entire)
            .finish()
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Spacing {
    /// The next token is a `Punct` that follows without a space.
    Joint,
    Alone,
}

/// A single character of an operator.
#[derive(Clone)]
pub struct Punct {
    pub(crate) ch: u8,
    pub(crate) spacing: Spacing,
    pub(crate) span: Span,
}

const PUNCTS: &str = "=<>!~+-*/%^&|@.,;:#$?'";

impl Punct {
    pub fn new(ch: char, spacing: Spacing) -> Punct {
        if !PUNCTS.contains(ch) {
            panic!("unsupported character `{:?}`", ch);
        }
        Punct { ch: ch as u8, spacing, span: Span::call_site() }
    }

    pub fn as_char(&self) -> char {
        self.ch as char
    }

    pub fn spacing(&self) -> Spacing {
        self.spacing
    }

    pub fn span(&self) -> Span {
        self.span
    }

    pub fn set_span(&mut self, span: Span) {
        self.span = span;
    }
}

impl fmt::Display for Punct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.as_char(), f)
    }
}

impl fmt::Debug for Punct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Punct")
            .field("ch", &self.as_char())
            .field("spacing", &self.spacing)
            .field("span", &self.span)
            .finish()
    }
}

impl PartialEq<char> for Punct {
    fn eq(&self, c: &char) -> bool {
        self.as_char() == *c
    }
}

impl PartialEq<Punct> for char {
    fn eq(&self, p: &Punct) -> bool {
        *self == p.as_char()
    }
}

/// An identifier or keyword.
#[derive(Clone)]
pub struct Ident {
    pub(crate) name: Rc<str>,
    pub(crate) raw: bool,
    pub(crate) span: Span,
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let starts = match chars.next() {
        Some(c) => c == '_' || c.is_alphabetic(),
        None => false,
    };
    starts && chars.all(|c| c == '_' || c.is_alphanumeric() || (!c.is_ascii() && !c.is_whitespace()))
}

impl Ident {
    /// Panics if `string` is not an identifier. `r#name` is not one either, see [`Ident::new_raw`].
    pub fn new(string: &str, span: Span) -> Ident {
        if !is_ident(string) {
            panic!("`{:?}` is not a valid identifier", string);
        }
        Ident { name: Rc::from(string), raw: false, span }
    }

    pub fn new_raw(string: &str, span: Span) -> Ident {
        if !is_ident(string) {
            panic!("`{:?}` is not a valid identifier", string);
        }
        if matches!(string, "_" | "self" | "Self" | "super" | "crate" | "$crate") {
            panic!("`{}` cannot be a raw identifier", string);
        }
        Ident { name: Rc::from(string), raw: true, span }
    }

    pub fn span(&self) -> Span {
        self.span
    }

    pub fn set_span(&mut self, span: Span) {
        self.span = span;
    }
}

impl fmt::Display for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.raw {
            f.write_str("r#")?;
        }
        f.write_str(&self.name)
    }
}

impl fmt::Debug for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ident").field("ident", &self.to_string()).field("span", &self.span).finish()
    }
}

/// A string, character or number. `text` is how the source writes it, `suffix` the length of its
/// type at the end.
#[derive(Clone)]
pub struct Literal {
    pub(crate) text: Rc<str>,
    pub(crate) suffix: usize,
    pub(crate) span: Span,
}

macro_rules! number_literals {
    ($($suffixed:ident $unsuffixed:ident $ty:ident)*) => {$(
        pub fn $suffixed(n: $ty) -> Literal {
            Literal::suffixed(n.to_string(), stringify!($ty))
        }

        pub fn $unsuffixed(n: $ty) -> Literal {
            Literal::suffixed(n.to_string(), "")
        }
    )*};
}

/// An error of [`Literal::str_value`] and its like.
#[non_exhaustive]
#[derive(Debug, PartialEq, Eq)]
pub enum ConversionErrorKind {
    FailedToUnescape,
    InvalidLiteralKind,
}

impl fmt::Display for ConversionErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ConversionErrorKind::FailedToUnescape => "failed to convert escape sequences",
            ConversionErrorKind::InvalidLiteralKind => "the literal is of another kind",
        })
    }
}

impl Error for ConversionErrorKind {}

impl Literal {
    fn suffixed(mut text: String, suffix: &str) -> Literal {
        text.push_str(suffix);
        Literal { text: Rc::from(text), suffix: suffix.len(), span: Span::call_site() }
    }

    number_literals! {
        u8_suffixed u8_unsuffixed u8
        u16_suffixed u16_unsuffixed u16
        u32_suffixed u32_unsuffixed u32
        u64_suffixed u64_unsuffixed u64
        u128_suffixed u128_unsuffixed u128
        usize_suffixed usize_unsuffixed usize
        i8_suffixed i8_unsuffixed i8
        i16_suffixed i16_unsuffixed i16
        i32_suffixed i32_unsuffixed i32
        i64_suffixed i64_unsuffixed i64
        i128_suffixed i128_unsuffixed i128
        isize_suffixed isize_unsuffixed isize
    }

    pub fn f32_unsuffixed(n: f32) -> Literal {
        if !n.is_finite() {
            panic!("Invalid float literal {}", n);
        }
        let mut repr = n.to_string();
        if !repr.contains('.') {
            repr.push_str(".0");
        }
        Literal::suffixed(repr, "")
    }

    pub fn f32_suffixed(n: f32) -> Literal {
        if !n.is_finite() {
            panic!("Invalid float literal {}", n);
        }
        Literal::suffixed(n.to_string(), "f32")
    }

    pub fn f64_unsuffixed(n: f64) -> Literal {
        if !n.is_finite() {
            panic!("Invalid float literal {}", n);
        }
        let mut repr = n.to_string();
        if !repr.contains('.') {
            repr.push_str(".0");
        }
        Literal::suffixed(repr, "")
    }

    pub fn f64_suffixed(n: f64) -> Literal {
        if !n.is_finite() {
            panic!("Invalid float literal {}", n);
        }
        Literal::suffixed(n.to_string(), "f64")
    }

    pub fn string(string: &str) -> Literal {
        let mut s = String::from("\"");
        for c in string.chars() {
            // A single quote needs no escape in a string.
            if c == '\'' {
                s.push(c);
            } else {
                s.extend(c.escape_debug());
            }
        }
        s.push('"');
        Literal::suffixed(s, "")
    }

    pub fn character(ch: char) -> Literal {
        let mut s = String::from("'");
        if ch == '"' {
            s.push(ch);
        } else {
            s.extend(ch.escape_debug());
        }
        s.push('\'');
        Literal::suffixed(s, "")
    }

    pub fn byte_character(byte: u8) -> Literal {
        let mut s = String::from("b'");
        if byte == b'"' {
            s.push('"');
        } else {
            push_escaped(&mut s, byte);
        }
        s.push('\'');
        Literal::suffixed(s, "")
    }

    pub fn byte_string(bytes: &[u8]) -> Literal {
        let mut s = String::from("b\"");
        for b in bytes {
            push_escaped(&mut s, *b);
        }
        s.push('"');
        Literal::suffixed(s, "")
    }

    pub fn c_string(string: &CStr) -> Literal {
        let mut s = String::from("c\"");
        for b in string.to_bytes() {
            push_escaped(&mut s, *b);
        }
        s.push('"');
        Literal::suffixed(s, "")
    }

    pub fn span(&self) -> Span {
        self.span
    }

    pub fn set_span(&mut self, span: Span) {
        self.span = span;
    }

    /// The span of a part of the literal, if the compiler still has its source.
    pub fn subspan<R: RangeBounds<usize>>(&self, range: R) -> Option<Span> {
        let start = match range.start_bound() {
            Bound::Included(n) => *n,
            Bound::Excluded(n) => *n + 1,
            Bound::Unbounded => 0,
        };
        let end = match range.end_bound() {
            Bound::Included(n) => Some(*n + 1),
            Bound::Excluded(n) => Some(*n),
            Bound::Unbounded => None,
        };
        host::subspan(self.span, start, end)
    }

    fn unescaped(&self, prefix: &str) -> Result<Vec<u8>, ConversionErrorKind> {
        let text = &self.text[..self.text.len() - self.suffix];
        let rest = text.strip_prefix(prefix).ok_or(ConversionErrorKind::InvalidLiteralKind)?;
        if let Some(raw) = rest.strip_prefix('r') {
            let hashes = raw.bytes().take_while(|b| *b == b'#').count();
            return match raw.get(hashes + 1..raw.len() - hashes - 1) {
                Some(s) if raw.as_bytes()[hashes] == b'"' => Ok(s.as_bytes().to_vec()),
                _ => Err(ConversionErrorKind::InvalidLiteralKind),
            };
        }
        if rest.len() < 2 || !rest.starts_with('"') {
            return Err(ConversionErrorKind::InvalidLiteralKind);
        }
        unescape(&rest[1..rest.len() - 1]).ok_or(ConversionErrorKind::FailedToUnescape)
    }

    pub fn str_value(&self) -> Result<String, ConversionErrorKind> {
        String::from_utf8(self.unescaped("")?).map_err(|_| ConversionErrorKind::FailedToUnescape)
    }

    /// The value of a C string, with the zero at its end.
    pub fn cstr_value(&self) -> Result<Vec<u8>, ConversionErrorKind> {
        let mut bytes = self.unescaped("c")?;
        bytes.push(0);
        Ok(bytes)
    }

    pub fn byte_str_value(&self) -> Result<Vec<u8>, ConversionErrorKind> {
        self.unescaped("b")
    }
}

fn push_escaped(s: &mut String, byte: u8) {
    for b in std::ascii::escape_default(byte) {
        s.push(b as char);
    }
}

fn unescape(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            let mut buf = [0; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            continue;
        }
        match chars.next()? {
            'n' => out.push(b'\n'),
            'r' => out.push(b'\r'),
            't' => out.push(b'\t'),
            '\\' => out.push(b'\\'),
            '0' => out.push(0),
            '\'' => out.push(b'\''),
            '"' => out.push(b'"'),
            'x' => {
                let hi = chars.next()?.to_digit(16)?;
                let lo = chars.next()?.to_digit(16)?;
                out.push((hi * 16 + lo) as u8);
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                let mut n = 0u32;
                loop {
                    match chars.next()? {
                        '}' => break,
                        '_' => {}
                        d => n = n.checked_mul(16)? + d.to_digit(16)?,
                    }
                }
                let mut buf = [0; 4];
                out.extend_from_slice(char::from_u32(n)?.encode_utf8(&mut buf).as_bytes());
            }
            '\n' => {
                while matches!(chars.peek(), Some(' ' | '\n' | '\t' | '\r')) {
                    chars.next();
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

impl FromStr for Literal {
    type Err = LexError;
    fn from_str(src: &str) -> Result<Literal, LexError> {
        let failed = || LexError::new(String::from("cannot parse string into token stream"));
        if src.starts_with(char::is_whitespace) || src.ends_with(char::is_whitespace) {
            return Err(failed());
        }
        let mut trees = host::parse(src)?.into_iter();
        let mut first = trees.next();
        // A number may have a sign.
        let mut negative = false;
        if let Some(TokenTree::Punct(p)) = &first {
            if p.as_char() == '-' && !src[1..].starts_with(char::is_whitespace) {
                negative = true;
                first = trees.next();
            }
        }
        match (first, trees.next()) {
            (Some(TokenTree::Literal(mut lit)), None) => {
                if negative {
                    if !lit.text.starts_with(|c: char| c.is_ascii_digit()) {
                        return Err(failed());
                    }
                    lit.text = Rc::from(format!("-{}", lit.text));
                }
                lit.span = Span::call_site();
                Ok(lit)
            }
            _ => Err(failed()),
        }
    }
}

impl fmt::Display for Literal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl fmt::Debug for Literal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (body, suffix) = self.text.split_at(self.text.len() - self.suffix);
        let kind = match body.as_bytes().first() {
            Some(b'"') => "Str",
            Some(b'\'') => "Char",
            Some(b'r') => "StrRaw",
            Some(b'b') if body.starts_with("b'") => "Byte",
            Some(b'b') if body.starts_with("br") => "ByteStrRaw",
            Some(b'b') => "ByteStr",
            Some(b'c') if body.starts_with("cr") => "CStrRaw",
            Some(b'c') => "CStr",
            _ if body.contains('.') => "Float",
            _ => "Integer",
        };
        let quoted = |c: char| matches!(c, '"' | '\'');
        let bare = body.trim_start_matches(|c: char| matches!(c, 'b' | 'c' | 'r' | '#')).trim_end_matches('#');
        let symbol = bare.trim_matches(quoted);
        f.debug_struct("Literal")
            .field("kind", &format_args!("{}", kind))
            .field("symbol", &symbol)
            .field("suffix", &if suffix.is_empty() { None } else { Some(suffix) })
            .field("span", &self.span)
            .finish()
    }
}
