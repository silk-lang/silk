//! The text of a token stream, spaced and broken into lines as rustc's pretty printer does. Macros
//! compare and show this text, so the line breaks matter.

use crate::{Delimiter, Source, Spacing, TokenStream, TokenTree};
use std::collections::VecDeque;

const MARGIN: isize = 78;
/// Deep indentation still leaves this much for the text.
const MIN_SPACE: isize = 60;
const INDENT: isize = 4;
/// The size of what does not fit on any line.
const HUGE: isize = 0xffff;

enum Item<'a> {
    Text(&'a str),
    Char(char),
    Break { blanks: isize, offset: isize },
    /// Opens a box. All breaks of a `consistent` box end the line if one does.
    Open { indent: isize, consistent: bool },
    Close,
}

enum Frame {
    Fits,
    Broken { outer_indent: isize, consistent: bool },
}

/// Oppen's algorithm: items wait in `items` until it is known whether what follows them fits.
struct Printer<'a> {
    out: String,
    /// What is left of the line.
    space: isize,
    /// Items with their sizes; negative while unknown.
    items: VecDeque<(Item<'a>, isize)>,
    /// The number of the first of `items` among all.
    first: usize,
    left_total: isize,
    right_total: isize,
    /// The numbers of the breaks and box ends without a size.
    open: VecDeque<usize>,
    frames: Vec<Frame>,
    indent: isize,
    /// Blanks to write before the next text.
    pending: isize,
    /// Whether the last item was a forced break.
    at_line_start: bool,
}

impl<'a> Printer<'a> {
    fn push(&mut self, item: Item<'a>, size: isize) -> usize {
        self.items.push_back((item, size));
        self.first + self.items.len() - 1
    }

    fn restart(&mut self) {
        self.left_total = 1;
        self.right_total = 1;
        self.first += self.items.len();
        self.items.clear();
    }

    fn open(&mut self, indent: isize, consistent: bool) {
        if self.open.is_empty() {
            self.restart();
        }
        let at = self.push(Item::Open { indent, consistent }, -self.right_total);
        self.open.push_back(at);
    }

    fn close(&mut self) {
        if self.open.is_empty() {
            self.write(Item::Close, 0);
        } else {
            let at = self.push(Item::Close, -1);
            self.open.push_back(at);
        }
    }

    fn line_break(&mut self, blanks: isize, offset: isize) {
        if self.open.is_empty() {
            self.restart();
        } else {
            self.settle(0);
        }
        let at = self.push(Item::Break { blanks, offset }, -self.right_total);
        self.open.push_back(at);
        self.right_total += blanks;
        self.at_line_start = blanks == HUGE;
    }

    fn text(&mut self, item: Item<'a>) {
        self.at_line_start = false;
        let len = item.len();
        if self.open.is_empty() {
            self.write(item, len);
            return;
        }
        self.push(item, len);
        self.right_total += len;
        while self.right_total - self.left_total > self.space {
            if self.open.front() == Some(&self.first) {
                self.open.pop_front();
                self.items[0].1 = HUGE;
            }
            self.advance();
            if self.items.is_empty() {
                break;
            }
        }
    }

    /// Writes the items whose sizes are known.
    fn advance(&mut self) {
        while let Some(&(_, size)) = self.items.front() {
            if size < 0 {
                break;
            }
            let (item, size) = self.items.pop_front().unwrap();
            self.first += 1;
            self.left_total += item.len();
            self.write(item, size);
        }
    }

    /// Sets the sizes that end here: of the last break, and of `depth` boxes around it.
    fn settle(&mut self, mut depth: usize) {
        while let Some(&at) = self.open.back() {
            let total = self.right_total;
            let entry = &mut self.items[at - self.first];
            match entry.0 {
                Item::Open { .. } => {
                    if depth == 0 {
                        break;
                    }
                    entry.1 += total;
                    depth -= 1;
                    self.open.pop_back();
                }
                Item::Close => {
                    entry.1 = 1;
                    depth += 1;
                    self.open.pop_back();
                }
                _ => {
                    entry.1 += total;
                    self.open.pop_back();
                    if depth == 0 {
                        break;
                    }
                }
            }
        }
    }

    fn write(&mut self, item: Item<'a>, size: isize) {
        match item {
            Item::Text(_) | Item::Char(_) => {
                for _ in 0..self.pending {
                    self.out.push(' ');
                }
                self.pending = 0;
                match item {
                    Item::Text(s) => self.out.push_str(s),
                    Item::Char(c) => self.out.push(c),
                    _ => {}
                }
                self.space -= size;
            }
            Item::Break { blanks, offset } => {
                let fits = match self.frames.last() {
                    Some(Frame::Fits) => true,
                    Some(Frame::Broken { consistent: true, .. }) => false,
                    _ => size <= self.space,
                };
                if fits {
                    self.pending += blanks;
                    self.space -= blanks;
                } else {
                    self.out.push('\n');
                    self.pending = self.indent + offset;
                    self.space = (MARGIN - self.pending).max(MIN_SPACE);
                }
            }
            Item::Open { indent, consistent } => {
                if size > self.space {
                    self.frames.push(Frame::Broken { outer_indent: self.indent, consistent });
                    self.indent += indent;
                } else {
                    self.frames.push(Frame::Fits);
                }
            }
            Item::Close => {
                if let Some(Frame::Broken { outer_indent, .. }) = self.frames.pop() {
                    self.indent = outer_indent;
                }
            }
        }
    }

    fn stream(&mut self, s: &'a TokenStream) {
        let trees = &s.0;
        let mut after_joint = false;
        let mut i = 0;
        while let Some(tree) = trees.get(i) {
            i += 1;
            let mut spaced = !tree.glued;
            if let Source::Doc(doc) = &tree.source {
                self.text(Item::Text(doc));
                self.line_break(HUGE, 0);
                // The attribute that the comment stands for: `#`, maybe `!`, and the brackets.
                while !matches!(trees[i].tt, TokenTree::Group(_)) {
                    i += 1;
                }
                i += 1;
                if i < trees.len() && !doc.starts_with("//") {
                    self.line_break(1, 0);
                }
                after_joint = false;
                continue;
            }
            let mut joint = false;
            match &tree.tt {
                TokenTree::Group(g) if g.delimiter == Delimiter::Brace => {
                    self.open(INDENT, true);
                    self.text(Item::Char('{'));
                    if !g.stream.is_empty() {
                        self.line_break(1, 0);
                        self.open(0, false);
                        self.stream(&g.stream);
                        self.close();
                        if !self.at_line_start {
                            self.line_break(1, -INDENT);
                        } else if let Some((Item::Break { offset, .. }, _)) = self.items.iter_mut().rev().find(|e| matches!(e.0, Item::Break { .. })) {
                            *offset = -INDENT;
                        }
                    }
                    self.text(Item::Char('}'));
                    self.close();
                }
                TokenTree::Group(g) => {
                    let (open, close) = match g.delimiter {
                        Delimiter::Parenthesis => ("(", ")"),
                        Delimiter::Bracket => ("[", "]"),
                        _ => ("", ""),
                    };
                    self.text(Item::Text(open));
                    self.open(0, false);
                    self.stream(&g.stream);
                    self.close();
                    self.text(Item::Text(close));
                }
                TokenTree::Punct(p) => {
                    self.text(Item::Char(p.as_char()));
                    joint = p.spacing() == Spacing::Joint;
                    spaced &= !joint;
                }
                TokenTree::Ident(t) => {
                    if t.raw {
                        self.text(Item::Text("r#"));
                    }
                    self.text(Item::Text(&t.name));
                }
                TokenTree::Literal(t) => self.text(Item::Text(&t.text)),
            }
            if let Some(next) = trees.get(i) {
                if spaced && space_between(&tree.tt, &next.tt, after_joint) {
                    self.line_break(1, 0);
                }
            }
            after_joint = joint;
        }
    }
}

impl Item<'_> {
    fn len(&self) -> isize {
        match self {
            Item::Text(s) => s.len() as isize,
            Item::Char(_) => 1,
            Item::Break { blanks, .. } => *blanks,
            _ => 0,
        }
    }
}

/// Whether `word` is a keyword that a parenthesis does not directly follow.
fn is_spaced_keyword(word: &str) -> bool {
    matches!(
        word,
        "as" | "async" | "await" | "break" | "const" | "continue" | "crate" | "dyn" | "else"
            | "enum" | "extern" | "false" | "for" | "if" | "impl" | "in" | "let" | "loop"
            | "match" | "mod" | "move" | "mut" | "ref" | "return" | "self" | "static" | "struct"
            | "super" | "trait" | "true" | "type" | "unsafe" | "use" | "where" | "while"
            | "abstract" | "become" | "box" | "do" | "final" | "macro" | "override" | "priv"
            | "try" | "typeof" | "unsized" | "virtual" | "yield" | "_"
    )
}

/// Whether two tokens that are not glued have a space between them. `after_joint` says that `a`
/// ends an operator of several characters.
fn space_between(a: &TokenTree, b: &TokenTree, after_joint: bool) -> bool {
    match (a, b) {
        (TokenTree::Punct(p), b) if p.as_char() == '.' && !after_joint => {
            matches!(b, TokenTree::Punct(_))
        }
        (TokenTree::Punct(p), TokenTree::Group(g))
            if p.as_char() == '#' && g.delimiter() == Delimiter::Bracket =>
        {
            false
        }
        (TokenTree::Punct(_), _) => true,
        (_, TokenTree::Punct(p)) if matches!(p.as_char(), ',' | ';' | '.') => {
            p.as_char() == '.' && p.spacing() == Spacing::Joint
        }
        (TokenTree::Ident(i), TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis => {
            !i.raw && is_spaced_keyword(&i.name)
        }
        _ => true,
    }
}

pub(crate) fn text_of(s: &TokenStream) -> String {
    let mut p = Printer {
        out: String::new(),
        space: MARGIN,
        items: VecDeque::new(),
        first: 0,
        left_total: 0,
        right_total: 0,
        open: VecDeque::new(),
        frames: Vec::new(),
        indent: 0,
        pending: 0,
        at_line_start: true,
    };
    p.stream(s);
    if !p.open.is_empty() {
        p.settle(0);
        p.advance();
    }
    p.out
}
