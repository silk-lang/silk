//! The connection between a macro and the compiler that runs it.
//!
//! The compiler calls the function that the macro's crate exports with a [`Call`]. Streams go
//! over as bytes: each tree starts with its kind, `END` closes a stream, numbers are little-endian
//! and text has its length in front. A span is a number that the compiler gives; the first three
//! stand for the call, mixed and definition site.

use crate::{Delimiter, Group, Ident, LexError, Literal, Punct, Source, Spacing, Span, TokenStream, TokenTree, Tree};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};
use std::ptr;
use std::rc::Rc;
use std::slice;

pub(crate) const CALL_SITE: u32 = 0;
pub(crate) const MIXED_SITE: u32 = 1;
pub(crate) const DEF_SITE: u32 = 2;

const END: u8 = 0;
const GROUP: u8 = 1;
const IDENT: u8 = 2;
const PUNCT: u8 = 3;
const LITERAL: u8 = 4;
/// The text of a documentation comment; its attribute follows as trees.
const DOC: u8 = 5;

/// One use of the exported function. The compiler makes the first with an `index` of `u32::MAX`, which
/// runs no macro.
#[repr(C)]
pub struct Call {
    ctx: *mut c_void,
    /// Answers a question of the macro. The answer lives until the next question.
    ask: unsafe extern "C" fn(ctx: *mut c_void, data: *const u8, len: usize, out: *mut Reply),
    input: *const u8,
    input_len: usize,
    index: u32,
    /// 0 for an output, 1 for a panic with the output as its message.
    status: u32,
    output: *const u8,
    output_len: usize,
}

#[repr(C)]
pub struct Reply {
    data: *const u8,
    len: usize,
}

/// A macro of a crate. The crate's metadata has its name.
#[derive(Copy, Clone)]
pub enum Macro {
    Bang(fn(TokenStream) -> TokenStream),
    Attribute(fn(TokenStream, TokenStream) -> TokenStream),
    Derive(fn(TokenStream) -> TokenStream),
}

thread_local! {
    static CALL: Cell<*mut Call> = const { Cell::new(ptr::null_mut()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn is_connected() -> bool {
    !CALL.get().is_null()
}

fn ask(question: &[u8]) -> &'static [u8] {
    let call = CALL.get();
    if call.is_null() {
        panic!("procedural macro API is used outside of a procedural macro");
    }
    let mut reply = Reply { data: ptr::null(), len: 0 };
    // The compiler keeps the call and the answer alive while the macro runs, and every caller
    // copies the answer before it asks again.
    unsafe {
        ((*call).ask)((*call).ctx, question.as_ptr(), question.len(), &mut reply);
        if reply.len == 0 {
            return &[];
        }
        slice::from_raw_parts(reply.data, reply.len)
    }
}

pub(crate) fn put_u32(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());
}

pub(crate) fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_u32(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> u8 {
        self.at += 1;
        self.data[self.at - 1]
    }

    fn u32(&mut self) -> u32 {
        let d = self.data;
        let at = self.at;
        self.at += 4;
        u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
    }

    fn text(&mut self) -> &'a str {
        let len = self.u32() as usize;
        self.at += len;
        // The compiler sends only text that it has read as UTF-8.
        unsafe { std::str::from_utf8_unchecked(&self.data[self.at - len..self.at]) }
    }

    fn span(&mut self) -> Span {
        Span::from_id(self.u32())
    }

    fn stream(&mut self) -> TokenStream {
        let mut trees = Vec::new();
        let mut source = Source::Unknown;
        loop {
            let kind = self.u8();
            if kind == END {
                return TokenStream::from_trees(trees);
            }
            if kind == DOC {
                source = Source::Doc(Rc::from(self.text()));
                continue;
            }
            let glued = self.u8() != 0;
            let tt = match kind {
                GROUP => {
                    let delimiter = match self.u8() {
                        0 => Delimiter::Parenthesis,
                        1 => Delimiter::Brace,
                        2 => Delimiter::Bracket,
                        _ => Delimiter::None,
                    };
                    let (open, close, entire) = (self.span(), self.span(), self.span());
                    let fragment = self.u32();
                    if fragment != 0 {
                        source = Source::Fragment(fragment);
                    }
                    TokenTree::Group(Group { delimiter, stream: self.stream(), open, close, entire })
                }
                IDENT => {
                    let raw = self.u8() != 0;
                    let span = self.span();
                    TokenTree::Ident(Ident { name: Rc::from(self.text()), raw, span })
                }
                PUNCT => {
                    let ch = self.u8();
                    let spacing = if self.u8() != 0 { Spacing::Joint } else { Spacing::Alone };
                    TokenTree::Punct(Punct { ch, spacing, span: self.span() })
                }
                _ => {
                    let suffix = self.u32() as usize;
                    let span = self.span();
                    TokenTree::Literal(Literal { text: Rc::from(self.text()), suffix, span })
                }
            };
            trees.push(Tree { tt, glued, source });
            source = Source::Unknown;
        }
    }
}

fn put_stream(out: &mut Vec<u8>, stream: &TokenStream) {
    for tree in stream.0.iter() {
        match &tree.tt {
            TokenTree::Group(g) => {
                let delimiter = match g.delimiter {
                    Delimiter::Parenthesis => 0,
                    Delimiter::Brace => 1,
                    Delimiter::Bracket => 2,
                    Delimiter::None => 3,
                };
                out.extend_from_slice(&[GROUP, tree.glued as u8, delimiter]);
                put_u32(out, g.open.id);
                put_u32(out, g.close.id);
                put_u32(out, g.entire.id);
                put_u32(out, if let Source::Fragment(n) = tree.source { n } else { 0 });
                put_stream(out, &g.stream);
            }
            TokenTree::Ident(t) => {
                out.extend_from_slice(&[IDENT, tree.glued as u8, t.raw as u8]);
                put_u32(out, t.span.id);
                put_bytes(out, t.name.as_bytes());
            }
            TokenTree::Punct(t) => {
                let joint = t.spacing == Spacing::Joint;
                out.extend_from_slice(&[PUNCT, tree.glued as u8, t.ch, joint as u8]);
                put_u32(out, t.span.id);
            }
            TokenTree::Literal(t) => {
                out.extend_from_slice(&[LITERAL, tree.glued as u8]);
                put_u32(out, t.suffix as u32);
                put_u32(out, t.span.id);
                put_bytes(out, t.text.as_bytes());
            }
        }
    }
    out.push(END);
}

pub(crate) fn parse(src: &str) -> Result<TokenStream, LexError> {
    let mut q = vec![b'P'];
    q.extend_from_slice(src.as_bytes());
    let mut r = Reader { data: ask(&q), at: 0 };
    if r.u8() == 0 {
        Ok(r.stream())
    } else {
        Err(LexError::new(String::from(r.text())))
    }
}

pub(crate) fn expand_expr(stream: &TokenStream) -> Option<TokenStream> {
    let mut q = vec![b'X'];
    put_stream(&mut q, stream);
    let mut r = Reader { data: ask(&q), at: 0 };
    (r.u8() == 0).then(|| r.stream())
}

fn optional_span(answer: &[u8]) -> Option<Span> {
    (answer.len() == 4).then(|| Reader { data: answer, at: 0 }.span())
}

pub(crate) fn span_pair(what: u8, a: Span, b: Span) -> Option<Span> {
    let mut q = vec![b'S', what];
    put_u32(&mut q, a.id);
    put_u32(&mut q, b.id);
    optional_span(ask(&q))
}

pub(crate) fn span_part(what: u8, a: Span) -> Option<Span> {
    span_pair(what, a, a)
}

pub(crate) fn subspan(a: Span, start: usize, end: Option<usize>) -> Option<Span> {
    let mut q = vec![b'S', b'u'];
    put_u32(&mut q, a.id);
    put_u32(&mut q, start as u32);
    put_u32(&mut q, end.map_or(u32::MAX, |n| n as u32));
    optional_span(ask(&q))
}

pub(crate) fn span_text(what: u8, a: Span) -> Option<String> {
    let mut q = vec![b'S', what];
    put_u32(&mut q, a.id);
    let mut r = Reader { data: ask(&q), at: 0 };
    (!r.data.is_empty()).then(|| String::from(r.text()))
}

pub(crate) struct Place {
    pub line: usize,
    pub column: usize,
    pub byte_start: usize,
    pub byte_end: usize,
}

pub(crate) fn span_place(a: Span) -> Place {
    let mut q = vec![b'S', b'a'];
    put_u32(&mut q, a.id);
    let mut r = Reader { data: ask(&q), at: 0 };
    let mut next = || r.u32() as usize;
    Place { line: next(), column: next(), byte_start: next(), byte_end: next() }
}

pub(crate) fn emit(diagnostic: &[u8]) {
    let mut q = vec![b'D'];
    q.extend_from_slice(diagnostic);
    ask(&q);
}

pub(crate) fn track_env(name: &str, value: Option<&str>) {
    let mut q = vec![b'E', value.is_some() as u8];
    put_bytes(&mut q, name.as_bytes());
    put_bytes(&mut q, value.unwrap_or("").as_bytes());
    ask(&q);
}

pub(crate) fn track_path(path: &str) {
    let mut q = vec![b'F'];
    q.extend_from_slice(path.as_bytes());
    ask(&q);
}

fn message_of(payload: Box<dyn Any + Send>) -> Vec<u8> {
    if let Some(s) = payload.downcast_ref::<String>() {
        s.as_bytes().to_vec()
    } else if let Some(s) = payload.downcast_ref::<&'static str>() {
        s.as_bytes().to_vec()
    } else {
        Vec::new()
    }
}

/// Runs one of the `macros` of a crate; what the exported function does.
///
/// # Safety
/// `call` comes from the compiler.
pub unsafe fn run(call: *mut Call, macros: &[Macro]) {
    let index = (*call).index as usize;
    let mut out = Vec::new();
    (*call).status = 0;
    if index >= macros.len() {
        // A panic becomes an error of the compiler, which shows the message.
        panic::set_hook(Box::new(|_| {}));
    } else {
        let outer = CALL.replace(call);
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            let mut r = Reader { data: slice::from_raw_parts((*call).input, (*call).input_len), at: 0 };
            let output = match macros[index] {
                Macro::Bang(f) | Macro::Derive(f) => f(r.stream()),
                Macro::Attribute(f) => {
                    let args = r.stream();
                    f(args, r.stream())
                }
            };
            let mut out = Vec::new();
            put_stream(&mut out, &output);
            out
        }));
        CALL.set(outer);
        match result {
            Ok(bytes) => out = bytes,
            Err(payload) => {
                (*call).status = 1;
                out = message_of(payload);
            }
        }
    }
    OUTPUT.with(|o| {
        let mut o = o.borrow_mut();
        *o = out;
        (*call).output = o.as_ptr();
        (*call).output_len = o.len();
    });
}
