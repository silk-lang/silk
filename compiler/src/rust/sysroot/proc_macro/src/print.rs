//! The text of a token stream, spaced as rustc's pretty printer does.

use crate::{Delimiter, Spacing, TokenStream, TokenTree};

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

pub(crate) fn stream(s: &TokenStream, out: &mut String) {
    let trees = &s.0;
    let mut after_joint = false;
    for (i, tree) in trees.iter().enumerate() {
        let mut glued = tree.glued;
        let mut joint = false;
        match &tree.tt {
            TokenTree::Group(g) => {
                let (open, close) = match g.delimiter {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::Brace if g.stream.is_empty() => ("{", "}"),
                    Delimiter::Brace => ("{ ", " }"),
                    Delimiter::None => ("", ""),
                };
                out.push_str(open);
                stream(&g.stream, out);
                out.push_str(close);
            }
            TokenTree::Punct(p) => {
                out.push(p.as_char());
                joint = p.spacing() == Spacing::Joint;
                glued |= joint;
            }
            TokenTree::Ident(t) => {
                if t.raw {
                    out.push_str("r#");
                }
                out.push_str(&t.name);
            }
            TokenTree::Literal(t) => out.push_str(&t.text),
        }
        if let Some(next) = trees.get(i + 1) {
            if !glued && space_between(&tree.tt, &next.tt, after_joint) {
                out.push(' ');
            }
        }
        after_joint = joint;
    }
}
