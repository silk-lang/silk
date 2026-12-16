pub mod unix;

#[cfg(unix)]
pub use unix as pal;
