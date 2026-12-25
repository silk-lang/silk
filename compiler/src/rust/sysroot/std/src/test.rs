use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use alloc_crate::vec::Vec;
use core::fmt;
use core::panic::AssertUnwindSafe;

use crate::process::Termination;
use crate::time::{Duration, Instant};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShouldPanic {
    No,
    Yes,
    YesWithMessage(&'static str),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TestType {
    UnitTest,
    IntegrationTest,
    DocTest,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestName {
    StaticTestName(&'static str),
    DynTestName(String),
}

impl TestName {
    #[inline]
    pub fn as_slice(&self) -> &str {
        match *self {
            TestName::StaticTestName(s) => s,
            TestName::DynTestName(ref s) => s.as_str(),
        }
    }
}

impl fmt::Display for TestName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_slice())
    }
}

pub enum TestFn {
    StaticTestFn(fn()),
    StaticBenchFn(fn(&mut Bencher)),
    DynTestFn(Box<dyn FnOnce() + Send>),
    DynBenchFn(Box<dyn Fn(&mut Bencher) + Send>),
}

impl fmt::Debug for TestFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            TestFn::StaticTestFn(_) => f.write_str("StaticTestFn"),
            TestFn::StaticBenchFn(_) => f.write_str("StaticBenchFn"),
            TestFn::DynTestFn(_) => f.write_str("DynTestFn"),
            TestFn::DynBenchFn(_) => f.write_str("DynBenchFn"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct TestDesc {
    pub name: TestName,
    pub ignore: bool,
    pub ignore_message: Option<&'static str>,
    pub source_file: &'static str,
    pub start_line: usize,
    pub start_col: usize,
    pub end_line: usize,
    pub end_col: usize,
    pub should_panic: ShouldPanic,
    pub compile_fail: bool,
    pub no_run: bool,
    pub test_type: TestType,
}

#[derive(Debug)]
pub struct TestDescAndFn {
    pub desc: TestDesc,
    pub testfn: TestFn,
}

pub struct Bencher {
    pub bytes: u64,
    ns_per_iter: u64,
}

impl Bencher {
    pub fn iter<T, F>(&mut self, mut inner: F)
    where
        F: FnMut() -> T,
    {
        let start = Instant::now();
        let iters = 100usize;
        for _ in 0..iters {
            let _ = black_box(inner());
        }
        let elapsed = start.elapsed();
        self.ns_per_iter = (elapsed.as_nanos() / iters as u128) as u64;
    }

    #[inline]
    pub fn ns_per_iter(&self) -> u64 {
        self.ns_per_iter
    }
}

#[inline]
pub fn black_box<T>(dummy: T) -> T {
    core::hint::black_box(dummy)
}

pub fn assert_test_result<T: Termination>(result: T) {
    let code = result.report();
    if code != crate::process::ExitCode::SUCCESS {
        panic!("the test returned a termination value with a non-zero status");
    }
}

struct TestOpts {
    filters: Vec<String>,
    exact: bool,
    list: bool,
    include_ignored: bool,
    ignored_only: bool,
    quiet: bool,
}

fn parse_opts(args: &[String]) -> TestOpts {
    let mut opts = TestOpts {
        filters: Vec::new(),
        exact: false,
        list: false,
        include_ignored: false,
        ignored_only: false,
        quiet: false,
    };
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--exact" => opts.exact = true,
            "--list" => opts.list = true,
            "--include-ignored" => opts.include_ignored = true,
            "--ignored" => opts.ignored_only = true,
            "--quiet" | "-q" => opts.quiet = true,
            "--nocapture" => {}
            s if s.starts_with('-') => {}
            s => opts.filters.push(String::from(s)),
        }
    }
    opts
}

fn matches_filter(name: &str, opts: &TestOpts) -> bool {
    if opts.filters.is_empty() {
        return true;
    }
    opts.filters.iter().any(|f| {
        if opts.exact {
            name == f.as_str()
        } else {
            name.contains(f.as_str())
        }
    })
}

fn run_single_test(desc: &TestDesc, run_fn: impl FnOnce()) -> core::result::Result<(), String> {
    let res = crate::panic::catch_unwind(AssertUnwindSafe(run_fn));
    match (desc.should_panic, res) {
        (ShouldPanic::No, Ok(())) => Ok(()),
        (ShouldPanic::No, Err(payload)) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                String::from(*s)
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                String::from("test panicked")
            };
            Err(msg)
        }
        (ShouldPanic::Yes, Ok(())) => Err(String::from("note: test did not panic as expected")),
        (ShouldPanic::Yes, Err(_)) => Ok(()),
        (ShouldPanic::YesWithMessage(expected), Ok(())) => Err(alloc_crate::fmt::format(
            format_args!("note: test did not panic as expected (expected `{}`)", expected),
        )),
        (ShouldPanic::YesWithMessage(expected), Err(payload)) => {
            let actual = if let Some(s) = payload.downcast_ref::<&str>() {
                *s
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.as_str()
            } else {
                ""
            };
            if actual.contains(expected) {
                Ok(())
            } else {
                Err(alloc_crate::fmt::format(format_args!(
                    "panic did not contain expected string\n  panic message: `{}`\n  expected substring: `{}`",
                    actual, expected
                )))
            }
        }
    }
}

pub fn test_main_static(tests: &[&TestDescAndFn]) {
    let args: Vec<String> = crate::env::args().collect();
    let opts = parse_opts(&args);

    if opts.list {
        for t in tests {
            if matches_filter(t.desc.name.as_slice(), &opts) {
                crate::println!("{}: test", t.desc.name.as_slice());
            }
        }
        return;
    }

    let start = Instant::now();
    let mut selected: Vec<&TestDescAndFn> = Vec::new();
    let mut filtered_out = 0usize;
    for &t in tests {
        if matches_filter(t.desc.name.as_slice(), &opts) {
            selected.push(t);
        } else {
            filtered_out += 1;
        }
    }

    crate::println!("\nrunning {} tests", selected.len());

    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut ignored = 0usize;
    let mut measured = 0usize;
    let mut failures: Vec<(&str, String)> = Vec::new();

    for t in selected {
        let name = t.desc.name.as_slice();
        let should_ignore = if opts.ignored_only {
            !t.desc.ignore
        } else if opts.include_ignored {
            false
        } else {
            t.desc.ignore
        };
        if should_ignore {
            ignored += 1;
            if !opts.quiet {
                crate::println!("test {} ... ignored", name);
            }
            continue;
        }

        let outcome = match t.testfn {
            TestFn::StaticTestFn(f) => run_single_test(&t.desc, f),
            TestFn::StaticBenchFn(f) => {
                let mut b = Bencher {
                    bytes: 0,
                    ns_per_iter: 0,
                };
                let r = run_single_test(&t.desc, || f(&mut b));
                if r.is_ok() {
                    measured += 1;
                    if !opts.quiet {
                        crate::println!("test {} ... bench: {} ns/iter (+/- 0)", name, b.ns_per_iter());
                    }
                    continue;
                }
                r
            }
            TestFn::DynTestFn(_) | TestFn::DynBenchFn(_) => {
                Err(String::from("dynamic test closures require owned TestDescAndFn"))
            }
        };

        match outcome {
            Ok(()) => {
                passed += 1;
                if !opts.quiet {
                    crate::println!("test {} ... ok", name);
                }
            }
            Err(msg) => {
                failed += 1;
                if !opts.quiet {
                    crate::println!("test {} ... FAILED", name);
                }
                failures.push((name, msg));
            }
        }
    }

    if !failures.is_empty() {
        crate::println!("\nfailures:\n");
        for (name, msg) in &failures {
            crate::println!("---- {} stdout ----\n{}\n", name, msg);
        }
        crate::println!("failures:");
        for (name, _) in &failures {
            crate::println!("    {}", name);
        }
    }

    let elapsed: Duration = start.elapsed();
    let status_str = if failed == 0 { "ok" } else { "FAILED" };
    crate::println!(
        "\ntest result: {}. {} passed; {} failed; {} ignored; {} measured; {} filtered out; finished in {:.2}s\n",
        status_str,
        passed,
        failed,
        ignored,
        measured,
        filtered_out,
        elapsed.as_secs_f64()
    );

    if failed > 0 {
        crate::process::exit(101);
    }
}

pub fn test_main(args: &[String], tests: Vec<TestDescAndFn>, _options: Option<()>) {
    let opts = parse_opts(args);
    let start = Instant::now();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut ignored = 0usize;
    let mut filtered_out = 0usize;
    let mut failures: Vec<(String, String)> = Vec::new();

    if opts.list {
        for t in &tests {
            if matches_filter(t.desc.name.as_slice(), &opts) {
                crate::println!("{}: test", t.desc.name.as_slice());
            }
        }
        return;
    }

    let mut run_list = Vec::new();
    for t in tests {
        if matches_filter(t.desc.name.as_slice(), &opts) {
            run_list.push(t);
        } else {
            filtered_out += 1;
        }
    }

    crate::println!("\nrunning {} tests", run_list.len());

    for t in run_list {
        let name = String::from(t.desc.name.as_slice());
        let should_ignore = if opts.ignored_only {
            !t.desc.ignore
        } else if opts.include_ignored {
            false
        } else {
            t.desc.ignore
        };
        if should_ignore {
            ignored += 1;
            if !opts.quiet {
                crate::println!("test {} ... ignored", name);
            }
            continue;
        }
        let desc = t.desc;
        let outcome = match t.testfn {
            TestFn::StaticTestFn(f) => run_single_test(&desc, f),
            #[cfg(silk_rustc)]
            TestFn::DynTestFn(f) => run_single_test(&desc, f),
            #[cfg(not(silk_rustc))]
            TestFn::DynTestFn(_) => Err(String::from("DynTestFn requires owned_box FnOnce")),
            TestFn::StaticBenchFn(f) => {
                let mut b = Bencher {
                    bytes: 0,
                    ns_per_iter: 0,
                };
                run_single_test(&desc, || f(&mut b))
            }
            TestFn::DynBenchFn(f) => {
                let mut b = Bencher {
                    bytes: 0,
                    ns_per_iter: 0,
                };
                run_single_test(&desc, || f(&mut b))
            }
        };
        match outcome {
            Ok(()) => {
                passed += 1;
                if !opts.quiet {
                    crate::println!("test {} ... ok", name);
                }
            }
            Err(msg) => {
                failed += 1;
                if !opts.quiet {
                    crate::println!("test {} ... FAILED", name);
                }
                failures.push((name, msg));
            }
        }
    }

    if !failures.is_empty() {
        crate::println!("\nfailures:\n");
        for (name, msg) in &failures {
            crate::println!("---- {} stdout ----\n{}\n", name, msg);
        }
    }

    let elapsed = start.elapsed();
    let status_str = if failed == 0 { "ok" } else { "FAILED" };
    crate::println!(
        "\ntest result: {}. {} passed; {} failed; {} ignored; 0 measured; {} filtered out; finished in {:.2}s\n",
        status_str,
        passed,
        failed,
        ignored,
        filtered_out,
        elapsed.as_secs_f64()
    );

    if failed > 0 {
        crate::process::exit(101);
    }
}
