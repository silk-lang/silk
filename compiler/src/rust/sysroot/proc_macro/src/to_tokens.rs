//! Values that `quote!` can put into a stream.

use crate::{Group, Ident, Literal, Punct, Span, TokenStream, TokenTree};
use std::borrow::Cow;
use std::ffi::{CStr, CString};
use std::rc::Rc;

pub trait ToTokens {
    fn to_tokens(&self, tokens: &mut TokenStream);

    fn to_token_stream(&self) -> TokenStream {
        let mut tokens = TokenStream::new();
        self.to_tokens(&mut tokens);
        tokens
    }

    fn into_token_stream(self) -> TokenStream
    where
        Self: Sized,
    {
        self.to_token_stream()
    }
}

macro_rules! trees {
    ($($ty:ident)*) => {$(
        impl ToTokens for $ty {
            fn to_tokens(&self, tokens: &mut TokenStream) {
                tokens.extend([TokenTree::$ty(self.clone())]);
            }
        }
    )*};
}
trees!(Group Ident Punct Literal);

impl ToTokens for TokenTree {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        tokens.extend([self.clone()]);
    }
}

impl ToTokens for TokenStream {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        tokens.extend([self.clone()]);
    }
}

macro_rules! literals {
    ($($ty:ident $make:ident)*) => {$(
        impl ToTokens for $ty {
            fn to_tokens(&self, tokens: &mut TokenStream) {
                Literal::$make(*self).to_tokens(tokens)
            }
        }
    )*};
}
literals! {
    u8 u8_suffixed u16 u16_suffixed u32 u32_suffixed u64 u64_suffixed u128 u128_suffixed
    usize usize_suffixed i8 i8_suffixed i16 i16_suffixed i32 i32_suffixed i64 i64_suffixed
    i128 i128_suffixed isize isize_suffixed f32 f32_suffixed f64 f64_suffixed char character
}

impl ToTokens for bool {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        Ident::new(if *self { "true" } else { "false" }, Span::call_site()).to_tokens(tokens)
    }
}

impl ToTokens for str {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        Literal::string(self).to_tokens(tokens)
    }
}

impl ToTokens for String {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        self.as_str().to_tokens(tokens)
    }
}

impl ToTokens for CStr {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        Literal::c_string(self).to_tokens(tokens)
    }
}

impl ToTokens for CString {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        self.as_c_str().to_tokens(tokens)
    }
}

impl<T: ToTokens> ToTokens for Option<T> {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        if let Some(t) = self {
            t.to_tokens(tokens);
        }
    }
}

impl<'a, T: ToOwned + ToTokens + ?Sized> ToTokens for Cow<'a, T> {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        (**self).to_tokens(tokens)
    }
}

macro_rules! pointers {
    ($($ty:ty)*) => {$(
        impl<T: ToTokens + ?Sized> ToTokens for $ty {
            fn to_tokens(&self, tokens: &mut TokenStream) {
                (**self).to_tokens(tokens)
            }
        }
    )*};
}
pointers!(&T &mut T Box<T> Rc<T>);
