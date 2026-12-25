//! Messages that a macro reports through the compiler.

use crate::{host, Span};

#[derive(Copy, Clone, Debug)]
#[non_exhaustive]
pub enum Level {
    Error,
    Warning,
    Note,
    Help,
}

/// What can be given as the places of a [`Diagnostic`].
pub trait MultiSpan {
    fn into_spans(self) -> Vec<Span>;
}

impl MultiSpan for Span {
    fn into_spans(self) -> Vec<Span> {
        vec![self]
    }
}

impl MultiSpan for Vec<Span> {
    fn into_spans(self) -> Vec<Span> {
        self
    }
}

impl<'a> MultiSpan for &'a [Span] {
    fn into_spans(self) -> Vec<Span> {
        self.to_vec()
    }
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    level: Level,
    message: String,
    spans: Vec<Span>,
    children: Vec<Diagnostic>,
}

macro_rules! child_methods {
    ($($spanned:ident $plain:ident $level:ident)*) => {$(
        pub fn $spanned<S: MultiSpan, T: Into<String>>(mut self, spans: S, message: T) -> Diagnostic {
            self.children.push(Diagnostic::spanned(spans, Level::$level, message));
            self
        }

        pub fn $plain<T: Into<String>>(mut self, message: T) -> Diagnostic {
            self.children.push(Diagnostic::new(Level::$level, message));
            self
        }
    )*};
}

impl Diagnostic {
    pub fn new<T: Into<String>>(level: Level, message: T) -> Diagnostic {
        Diagnostic { level, message: message.into(), spans: Vec::new(), children: Vec::new() }
    }

    pub fn spanned<S: MultiSpan, T: Into<String>>(spans: S, level: Level, message: T) -> Diagnostic {
        Diagnostic { level, message: message.into(), spans: spans.into_spans(), children: Vec::new() }
    }

    child_methods! {
        span_error error Error
        span_warning warning Warning
        span_note note Note
        span_help help Help
    }

    pub fn level(&self) -> Level {
        self.level
    }

    pub fn set_level(&mut self, level: Level) {
        self.level = level;
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn set_message<T: Into<String>>(&mut self, message: T) {
        self.message = message.into();
    }

    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    pub fn set_spans<S: MultiSpan>(&mut self, spans: S) {
        self.spans = spans.into_spans();
    }

    pub fn children(&self) -> Children<'_> {
        Children(self.children.iter())
    }

    /// Shows the message. An error makes the compilation fail.
    pub fn emit(self) {
        let mut out = Vec::new();
        self.encode(&mut out);
        host::emit(&out);
    }

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(self.level as u8);
        host::put_bytes(out, self.message.as_bytes());
        host::put_u32(out, self.spans.len() as u32);
        for s in &self.spans {
            host::put_u32(out, s.id);
        }
        host::put_u32(out, self.children.len() as u32);
        for c in &self.children {
            c.encode(out);
        }
    }
}

/// The notes below a [`Diagnostic`].
#[derive(Clone, Debug)]
pub struct Children<'a>(std::slice::Iter<'a, Diagnostic>);

impl<'a> Iterator for Children<'a> {
    type Item = &'a Diagnostic;

    fn next(&mut self) -> Option<&'a Diagnostic> {
        self.0.next()
    }
}
