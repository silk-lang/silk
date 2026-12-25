use crate::process::Termination;

#[cfg_attr(silk_rustc, lang = "start")]
pub fn lang_start<T: Termination + 'static>(
    main: fn() -> T,
    argc: isize,
    argv: *const *const u8,
) -> isize {
    let _ = (argc, argv);
    crate::thread::set_main_thread();
    crate::panic::__silk_install_check_hook();
    // Writing to a closed pipe is an error, not the end of the program.
    unsafe {
        let _ = crate::sys::unix::signal(crate::sys::unix::SIGPIPE, crate::sys::unix::SIG_IGN);
    }
    let code = match crate::panic::catch_unwind(main) {
        Ok(res) => res.report().to_i32() as isize,
        Err(_) => 101,
    };
    crate::io::stdio::flush_at_exit();
    code
}
