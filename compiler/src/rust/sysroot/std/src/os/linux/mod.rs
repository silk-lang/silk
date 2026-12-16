pub mod fs {
    pub use crate::os::unix::fs::MetadataExt;
}

pub mod process {
    pub use crate::os::unix::process::{CommandExt, ExitStatusExt};
}
