//! What a macro reads besides its input, so that a build tool runs it again after a change.

use crate::host;
use std::env::{self, VarError};
use std::ffi::OsStr;
use std::path::Path;

/// Reads an environment variable and tells the compiler about it.
pub fn env_var<K: AsRef<OsStr> + AsRef<str>>(key: K) -> Result<String, VarError> {
    let name = AsRef::<str>::as_ref(&key);
    let value = env::var(name);
    host::track_env(name, value.as_ref().ok().map(|s| s.as_str()));
    value
}

/// Tells the compiler that the output depends on the file at `path`.
pub fn path<P: AsRef<Path>>(path: P) {
    if let Some(p) = path.as_ref().to_str() {
        host::track_path(p);
    }
}
