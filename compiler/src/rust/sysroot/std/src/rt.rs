use crate::panic::AssertUnwindSafe;
use crate::process::Termination;

#[cfg_attr(silk_rustc, lang = "start")]
pub fn lang_start<T: Termination + 'static>(
    main: fn() -> T,
    argc: isize,
    argv: *const *const u8,
) -> isize {
    let _ = (argc, argv);
    run_main(|| main().report().to_i32())
}

/// Sets the thread and signals up, runs `main` and returns the exit code of the program.
pub(crate) fn run_main(main: impl FnOnce() -> i32) -> isize {
    crate::thread::set_main_thread();
    crate::panic::__silk_install_check_hook();
    // Writing to a closed pipe is an error, not the end of the program.
    unsafe {
        let _ = crate::sys::unix::signal(crate::sys::unix::SIGPIPE, crate::sys::unix::SIG_IGN);
    }
    let code = match crate::panic::catch_unwind(AssertUnwindSafe(main)) {
        Ok(code) => code as isize,
        Err(payload) => {
            let payload = AssertUnwindSafe(payload);
            if let Err(second) = crate::panic::catch_unwind(move || drop({ payload }.0)) {
                core::mem::forget(second);
                crate::panic::runtime_abort("drop of the panic payload panicked");
            }
            101
        }
    };
    crate::io::stdio::flush_at_exit();
    code
}
