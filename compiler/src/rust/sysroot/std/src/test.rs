//! The harness of `rustc --test`: runs the `#[test]` functions of a program and reports as libtest
//! does. The compiler makes the table of tests and calls [`__silk_test_main`] with it.

use alloc_crate::boxed::Box;
use alloc_crate::collections::VecDeque;
use alloc_crate::format;
use alloc_crate::string::{String, ToString};
use alloc_crate::sync::Arc;
use alloc_crate::vec::Vec;
use core::any::{Any, TypeId};
use core::num::NonZero;

use crate::fs::File;
use crate::io::stdio::set_output_capture;
use crate::io::{IsTerminal, Write};
use crate::panic::AssertUnwindSafe;
use crate::process::Termination;
use crate::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use crate::sync::Mutex;
use crate::time::{Duration, Instant};
use crate::{env, eprint, eprintln, print, println, thread};

/// A string of the compiler's table.
#[repr(C)]
pub struct StaticText {
    data: *const u8,
    len: usize,
}

impl StaticText {
    fn get(&self) -> &'static str {
        if self.len == 0 {
            return "";
        }
        unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(self.data, self.len)) }
    }
}

/// One `#[test]` function. The compiler lays the table out, so changes here need changes there.
#[repr(C)]
pub struct StaticTest {
    function: *const (),
    run: fn(*const ()) -> Result<(), String>,
    name: StaticText,
    ignore_message: StaticText,
    expected: StaticText,
    file: StaticText,
    line: u32,
    column: u32,
    /// 0: no, 1: any panic, 2: a panic with `expected` in its message.
    should_panic: u8,
    ignore: u8,
}

unsafe impl Sync for StaticTest {}

/// Calls a test function: a panic, an `Err` and an unsuccessful `ExitCode` are failures.
pub fn __silk_run_test<T: Termination>(function: *const ()) -> Result<(), String> {
    let function: fn() -> T = unsafe { core::mem::transmute(function) };
    let code = function().report().to_i32();
    if code == 0 {
        Ok(())
    } else {
        Err(format!(
            "the test returned a termination value with a non-zero status code ({code}) which indicates a failure"
        ))
    }
}

/// The `main` of a program that is built with `--test`. The tests are sorted by name.
pub extern "C" fn __silk_test_main(tests: *const StaticTest, count: usize) -> i32 {
    crate::rt::run_main(|| {
        let tests: &'static [StaticTest] =
            if count == 0 { &[] } else { unsafe { core::slice::from_raw_parts(tests, count) } };
        test_main(tests)
    }) as i32
}

const ERROR_EXIT_CODE: i32 = 101;
/// A test that runs for longer than this is announced.
const SLOW_TEST: Duration = Duration::from_secs(60);
/// The results that `--quiet` puts on one line.
const QUIET_COLUMNS: usize = 88;

const OK: &str = "\x1b[32m";
const FAILED: &str = "\x1b[31m";
const IGNORED: &str = "\x1b[33m";

#[derive(PartialEq)]
enum Color {
    Auto,
    Always,
    Never,
}

#[derive(PartialEq)]
enum RunIgnored {
    No,
    Yes,
    Only,
}

struct Options {
    filters: Vec<String>,
    skip: Vec<String>,
    exact: bool,
    exclude_should_panic: bool,
    run_ignored: RunIgnored,
    run_tests: bool,
    list: bool,
    fail_fast: bool,
    capture: bool,
    show_output: bool,
    terse: bool,
    color: Color,
    threads: Option<usize>,
    log: Option<String>,
}

/// The long names of the options without a value, `h`, `q` and `nocapture` among them.
const FLAGS: &[&str] = &[
    "include-ignored",
    "ignored",
    "force-run-in-process",
    "exclude-should-panic",
    "test",
    "bench",
    "list",
    "fail-fast",
    "help",
    "no-capture",
    "nocapture",
    "quiet",
    "exact",
    "show-output",
    "report-time",
    "ensure-time",
    "shuffle",
];
/// The options with a value, and whether they can be given more than once.
const VALUES: &[(&str, bool)] = &[
    ("logfile", false),
    ("test-threads", true),
    ("skip", true),
    ("color", true),
    ("format", false),
    ("shuffle-seed", false),
    ("Z", false),
];
const UNSTABLE_FLAGS: &[&str] = &[
    "force-run-in-process",
    "exclude-should-panic",
    "fail-fast",
    "report-time",
    "ensure-time",
    "shuffle",
];

/// The options and filters of a command line, as given.
struct Matches {
    given: Vec<(&'static str, String)>,
    free: Vec<String>,
}

impl Matches {
    fn has(&self, name: &str) -> bool {
        self.given.iter().any(|(n, _)| *n == name)
    }

    fn value<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        self.values(name).next()
    }

    fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.given.iter().filter(move |(n, _)| *n == name).map(|(_, v)| v.as_str())
    }

    fn add(&mut self, name: &'static str, value: String, again: bool) -> Result<(), String> {
        if !again && self.has(name) {
            return Err(format!("Option '{name}' given more than once"));
        }
        self.given.push((name, value));
        Ok(())
    }
}

fn parse_arguments(args: &[String]) -> Result<Matches, String> {
    let mut found = Matches { given: Vec::new(), free: Vec::new() };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            found.free.extend(args.by_ref().cloned());
        } else if let Some(long) = arg.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (long, None),
            };
            if let Some(&flag) = FLAGS.iter().find(|f| **f == name) {
                if value.is_some() {
                    return Err(format!("Option '{name}' does not take an argument"));
                }
                found.add(flag, String::new(), false)?;
            } else if let Some(&(option, again)) = VALUES.iter().find(|(n, _)| n.len() > 1 && *n == name) {
                let value = match value {
                    Some(value) => value.to_string(),
                    None => match args.next() {
                        Some(value) => value.clone(),
                        None => return Err(format!("Argument to option '{name}' missing")),
                    },
                };
                found.add(option, value, again)?;
            } else {
                return Err(format!("Unrecognized option: '{name}'"));
            }
        } else if arg.len() > 1 && arg.starts_with('-') {
            let mut rest = arg[1..].chars();
            while let Some(c) = rest.next() {
                match c {
                    'h' => found.add("help", String::new(), false)?,
                    'q' => found.add("quiet", String::new(), false)?,
                    'Z' => {
                        let value = match rest.as_str() {
                            "" => match args.next() {
                                Some(value) => value.clone(),
                                None => return Err("Argument to option 'Z' missing".to_string()),
                            },
                            value => value.to_string(),
                        };
                        rest = "".chars();
                        found.add("Z", value, false)?;
                    }
                    c => return Err(format!("Unrecognized option: '{c}'")),
                }
            }
        } else {
            found.free.push(arg.clone());
        }
    }
    Ok(found)
}

fn options_of(given: Matches) -> Result<Options, String> {
    let mut unstable = false;
    if let Some(value) = given.value("Z") {
        if env::var("RUSTC_BOOTSTRAP").is_err() {
            return Err("the option `Z` is only accepted on the nightly compiler".to_string());
        }
        if value != "unstable-options" {
            return Err("Unrecognized option to `Z`".to_string());
        }
        unstable = true;
    }
    const NIGHTLY: &str = "is only accepted on the nightly compiler with -Z unstable-options";
    for flag in UNSTABLE_FLAGS {
        if given.has(flag) && !unstable {
            return Err(format!("The \"{flag}\" flag {NIGHTLY}"));
        }
    }
    if given.has("shuffle-seed") && !unstable {
        return Err(format!("The \"shuffle-seed\" option {NIGHTLY}"));
    }
    for name in ["report-time", "ensure-time", "shuffle", "shuffle-seed"] {
        if given.has(name) {
            return Err(format!("\"{name}\" is not implemented"));
        }
    }
    let run_ignored = match (given.has("include-ignored"), given.has("ignored")) {
        (true, true) => {
            return Err("the options --include-ignored and --ignored are mutually exclusive".to_string());
        }
        (true, false) => RunIgnored::Yes,
        (false, true) => RunIgnored::Only,
        (false, false) => RunIgnored::No,
    };
    let no_capture = given.has("nocapture")
        || given.has("no-capture")
        || env::var("RUST_TEST_NOCAPTURE").is_ok_and(|v| v != "0");
    let mut threads = None;
    for value in given.values("test-threads") {
        threads = match value.parse::<usize>() {
            Ok(0) => return Err("argument for --test-threads must not be 0".to_string()),
            Ok(n) => Some(n),
            Err(e) => return Err(format!("argument for --test-threads must be a number > 0 (error: {e})")),
        };
    }
    let mut color = Color::Auto;
    for value in given.values("color") {
        color = match value {
            "auto" => Color::Auto,
            "always" => Color::Always,
            "never" => Color::Never,
            v => return Err(format!("argument for --color must be auto, always, or never (was {v})")),
        };
    }
    let terse = match given.value("format") {
        None => given.has("quiet"),
        Some("pretty") => false,
        Some("terse") => true,
        Some(format @ ("json" | "junit")) => {
            return Err(if unstable {
                format!("the \"{format}\" format is not implemented")
            } else {
                format!("The \"{format}\" format {NIGHTLY}")
            });
        }
        Some(v) => {
            return Err(format!("argument for --format must be pretty, terse, json or junit (was {v})"));
        }
    };
    if given.has("logfile") {
        eprint!("warning: `--logfile` is deprecated");
    }
    Ok(Options {
        skip: given.values("skip").map(String::from).collect(),
        exact: given.has("exact"),
        exclude_should_panic: given.has("exclude-should-panic"),
        run_ignored,
        run_tests: !given.has("bench") || given.has("test"),
        list: given.has("list"),
        fail_fast: given.has("fail-fast"),
        capture: !no_capture,
        show_output: given.has("show-output"),
        terse,
        color,
        threads,
        log: given.value("logfile").map(String::from),
        filters: given.free,
    })
}

/// A test that is to run, or to be reported as ignored.
#[derive(Clone, Copy)]
struct Test {
    test: &'static StaticTest,
    ignore: bool,
}

impl Test {
    fn name(&self) -> &'static str {
        self.test.name.get()
    }

    fn title(&self) -> String {
        let mode = if !self.ignore && self.test.should_panic != 0 { " - should panic" } else { "" };
        format!("test {}{mode} ... ", self.name())
    }
}

fn selected(options: &Options, tests: &'static [StaticTest]) -> Vec<Test> {
    let matches = |name: &str, filter: &String| {
        if options.exact { name == filter.as_str() } else { name.contains(filter.as_str()) }
    };
    tests
        .iter()
        .filter(|test| {
            let name = test.name.get();
            (options.filters.is_empty() || options.filters.iter().any(|f| matches(name, f)))
                && !options.skip.iter().any(|f| matches(name, f))
                && !(options.exclude_should_panic && test.should_panic != 0)
                && (options.run_ignored != RunIgnored::Only || test.ignore != 0)
        })
        .map(|test| Test { test, ignore: test.ignore != 0 && options.run_ignored == RunIgnored::No })
        .collect()
}

#[derive(PartialEq)]
enum Outcome {
    Ok,
    Failed(Option<String>),
    Ignored,
}

/// A test that has ended, with what it has written.
struct Completed {
    id: usize,
    outcome: Outcome,
    output: Vec<u8>,
}

fn outcome_of(test: &StaticTest, result: Result<Result<(), String>, Box<dyn Any + Send>>) -> Outcome {
    let payload: Option<Box<dyn Any + Send>> = match result {
        Ok(Ok(())) => None,
        Ok(Err(message)) => Some(Box::new(message)),
        Err(payload) => Some(payload),
    };
    let expected = test.expected.get();
    match (test.should_panic, payload) {
        (0, None) | (1, Some(_)) => Outcome::Ok,
        (0, Some(_)) => Outcome::Failed(None),
        (_, None) => Outcome::Failed(Some(format!(
            "test did not panic as expected at {}:{}:{}",
            test.file.get(),
            test.line,
            test.column
        ))),
        (_, Some(payload)) => {
            let message = match payload.downcast_ref::<String>() {
                Some(message) => Some(message.as_str()),
                None => payload.downcast_ref::<&'static str>().copied(),
            };
            match message {
                Some(message) if message.contains(expected) => Outcome::Ok,
                Some(message) => Outcome::Failed(Some(format!(
                    "panic did not contain expected string\n      panic message: {message:?}\n expected substring: {expected:?}"
                ))),
                None => {
                    let id: TypeId = (*payload).type_id();
                    Outcome::Failed(Some(format!(
                        "expected panic with string value,\n found non-string value: `{id:?}`\n     expected substring: {expected:?}"
                    )))
                }
            }
        }
    }
}

/// Starts a test in a thread of its own; it sends its result when it ends.
fn start(id: usize, test: Test, capture: bool, results: &Sender<Completed>) -> Option<thread::JoinHandle<()>> {
    if test.ignore {
        let _ = results.send(Completed { id, outcome: Outcome::Ignored, output: Vec::new() });
        return None;
    }
    let results = results.clone();
    let run = move || {
        let output = Arc::new(Mutex::new(Vec::new()));
        if capture {
            set_output_capture(Some(output.clone()));
        }
        let function = AssertUnwindSafe(test.test);
        let result = crate::panic::catch_unwind(move || {
            let test = function.0;
            (test.run)(test.function)
        });
        set_output_capture(None);
        let outcome = outcome_of(test.test, result);
        let output = output.lock().unwrap_or_else(|e| e.into_inner()).to_vec();
        let _ = results.send(Completed { id, outcome, output });
    };
    match thread::Builder::new().name(test.name().to_string()).spawn(run) {
        Ok(handle) => Some(handle),
        Err(e) => panic!("failed to spawn thread to run test: {e}"),
    }
}

struct Report {
    terse: bool,
    color: bool,
    /// Whether tests run at the same time: the title is written with the result then.
    parallel: bool,
    total: usize,
    count: usize,
    column: usize,
    passed: Vec<(&'static str, Vec<u8>)>,
    failed: Vec<(&'static str, Vec<u8>)>,
    ignored: usize,
    log: Option<File>,
}

impl Report {
    fn write(&self, text: &str) {
        print!("{text}");
        let _ = crate::io::stdout().flush();
    }

    fn write_word(&self, word: &str, color: &str) {
        if self.color {
            self.write(&format!("{color}{word}\x1b[m"));
        } else {
            self.write(word);
        }
    }

    fn started(&self, test: Test) {
        if !self.terse && !self.parallel {
            self.write(&test.title());
        }
    }

    fn progress(&mut self) {
        self.write(&format!(" {}/{}\n", self.count, self.total));
        self.column = 0;
    }

    fn short_result(&mut self, word: &str, color: &str) {
        self.write_word(word, color);
        self.count += 1;
        self.column += 1;
        if self.column % QUIET_COLUMNS == QUIET_COLUMNS - 1 {
            self.progress();
        }
    }

    fn completed(&mut self, test: Test, done: Completed) {
        let name = test.name();
        let reason = test.test.ignore_message.get();
        let ignored =
            if reason.is_empty() { "ignored".to_string() } else { format!("ignored, {reason}") };
        if let Some(log) = &mut self.log {
            let word = match &done.outcome {
                Outcome::Ok => "ok".to_string(),
                Outcome::Failed(None) => "failed".to_string(),
                Outcome::Failed(Some(message)) => format!("failed: {message}"),
                Outcome::Ignored if reason.is_empty() => "ignored".to_string(),
                Outcome::Ignored => format!("ignored: {reason}"),
            };
            let _ = log.write_all(format!("{word} {name}\n").as_bytes());
        }
        if self.terse {
            match done.outcome {
                Outcome::Ok => self.short_result(".", OK),
                Outcome::Ignored => self.short_result("i", IGNORED),
                Outcome::Failed(_) => {
                    if self.column != 0 {
                        self.progress();
                    }
                    self.count += 1;
                    self.write(&format!("{name} --- "));
                    self.write_word("FAILED", FAILED);
                    self.write("\n");
                }
            }
        } else {
            if self.parallel {
                self.write(&test.title());
            }
            match done.outcome {
                Outcome::Ok => self.write_word("ok", OK),
                Outcome::Ignored => self.write_word(&ignored, IGNORED),
                Outcome::Failed(_) => self.write_word("FAILED", FAILED),
            }
            self.write("\n");
        }
        let mut output = done.output;
        match done.outcome {
            Outcome::Ok => self.passed.push((name, output)),
            Outcome::Ignored => self.ignored += 1,
            Outcome::Failed(message) => {
                if let Some(message) = message {
                    output.extend_from_slice(format!("note: {message}").as_bytes());
                }
                self.failed.push((name, output));
            }
        }
    }

    fn section(&self, title: &str, tests: &[(&'static str, Vec<u8>)]) {
        self.write(&format!("\n{title}:\n"));
        let mut text = String::new();
        for (name, output) in tests {
            if !output.is_empty() {
                text.push_str(&format!("---- {name} stdout ----\n{}\n", String::from_utf8_lossy(output)));
            }
        }
        if !text.is_empty() {
            self.write("\n");
            self.write(&text);
        }
        self.write(&format!("\n{title}:\n"));
        let mut names: Vec<&str> = tests.iter().map(|(name, _)| *name).collect();
        names.sort();
        for name in names {
            self.write(&format!("    {name}\n"));
        }
    }
}

/// How many tests run at the same time when the command line does not say.
fn default_threads() -> usize {
    match env::var("RUST_TEST_THREADS") {
        Ok(value) => match value.parse::<NonZero<usize>>() {
            Ok(n) => n.get(),
            Err(_) => panic!("RUST_TEST_THREADS is `{value}`, should be a positive integer."),
        },
        Err(_) => thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
    }
}

/// Waits for the next result and announces the tests that take long.
fn next_result(
    results: &Receiver<Completed>,
    running: &mut Vec<Running>,
    report: &Report,
    tests: &[Test],
) -> Completed {
    loop {
        let now = Instant::now();
        let mut wait = SLOW_TEST;
        for test in running.iter_mut().filter(|t| !t.announced) {
            let age = now.duration_since(test.started);
            if age >= SLOW_TEST {
                test.announced = true;
                let name = tests[test.id].name();
                report.write(&format!(
                    "test {name} has been running for over {} seconds\n",
                    SLOW_TEST.as_secs()
                ));
            } else {
                wait = wait.min(SLOW_TEST - age);
            }
        }
        match results.recv_timeout(wait) {
            Ok(done) => return done,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => unreachable!(),
        }
    }
}

struct Running {
    id: usize,
    started: Instant,
    announced: bool,
    thread: Option<thread::JoinHandle<()>>,
}

fn run_tests(options: &Options, tests: &[Test], threads: usize, report: &mut Report) {
    let (sender, results) = channel();
    let mut remaining: VecDeque<usize> = (0..tests.len()).collect();
    let mut running: Vec<Running> = Vec::new();
    while !remaining.is_empty() || !running.is_empty() {
        while running.len() < threads {
            let Some(id) = remaining.pop_front() else { break };
            let test = Test { ignore: tests[id].ignore || !options.run_tests, ..tests[id] };
            report.started(test);
            let thread = start(id, test, options.capture, &sender);
            running.push(Running { id, started: Instant::now(), announced: threads == 1, thread });
        }
        let mut done = next_result(&results, &mut running, report, tests);
        let at = running.iter().position(|t| t.id == done.id).unwrap();
        if let Some(thread) = running.remove(at).thread {
            if thread.join().is_err() && done.outcome == Outcome::Ok {
                done.outcome = Outcome::Failed(Some("panicked after reporting success".to_string()));
            }
        }
        let failed = matches!(done.outcome, Outcome::Failed(_));
        let test = tests[done.id];
        report.completed(test, done);
        if failed && options.fail_fast {
            break;
        }
    }
}

/// Lets a panic that cannot unwind show what its test has written before the program is aborted.
fn show_output_of_aborting_test() {
    let hook = crate::panic::take_hook();
    crate::panic::set_hook(Box::new(move |info| {
        if !info.can_unwind() {
            core::mem::forget(crate::io::stderr().lock());
            let mut stdout = core::mem::ManuallyDrop::new(crate::io::stdout().lock());
            if let Some(captured) = set_output_capture(None) {
                if let Ok(data) = captured.lock() {
                    let _ = stdout.write_all(&data);
                    let _ = stdout.flush();
                }
            }
        }
        hook(info);
    }));
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

fn test_main(tests: &'static [StaticTest]) -> i32 {
    let args: Vec<String> = env::args().collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let options = match parse_arguments(rest) {
        Ok(given) if given.has("help") => {
            println!("Usage: {} [OPTIONS] [FILTERS...]\n{HELP}", args[0]);
            return 0;
        }
        given => given.and_then(options_of),
    };
    let options = match options {
        Ok(options) => options,
        Err(message) => {
            eprintln!("error: {message}");
            return ERROR_EXIT_CODE;
        }
    };
    let mut log = None;
    if let Some(path) = &options.log {
        match File::create(path) {
            Ok(file) => log = Some(file),
            Err(e) => {
                eprintln!("error: io error when listing tests: {e:?}");
                return ERROR_EXIT_CODE;
            }
        }
    }
    let chosen = selected(&options, tests);
    if options.list {
        for test in &chosen {
            println!("{}: test", test.name());
            if let Some(log) = &mut log {
                let _ = log.write_all(format!("test {}\n", test.name()).as_bytes());
            }
        }
        if !options.terse {
            let gap = if chosen.is_empty() { "" } else { "\n" };
            println!("{gap}{}, 0 benchmarks", plural(chosen.len(), "test"));
        }
        return 0;
    }
    if options.capture {
        show_output_of_aborting_test();
    }
    let threads = options.threads.unwrap_or_else(default_threads);
    let mut report = Report {
        terse: options.terse,
        color: match options.color {
            Color::Auto => options.capture && crate::io::stdout().is_terminal(),
            Color::Always => true,
            Color::Never => false,
        },
        parallel: threads > 1,
        total: chosen.len(),
        count: 0,
        column: 0,
        passed: Vec::new(),
        failed: Vec::new(),
        ignored: 0,
        log,
    };
    let started = Instant::now();
    report.write(&format!("\nrunning {}\n", plural(chosen.len(), "test")));
    run_tests(&options, &chosen, threads, &mut report);
    if options.show_output {
        report.section("successes", &report.passed);
    }
    if !report.failed.is_empty() {
        report.section("failures", &report.failed);
    }
    report.write("\ntest result: ");
    if report.failed.is_empty() {
        report.write_word("ok", OK);
    } else {
        report.write_word("FAILED", FAILED);
    }
    report.write(&format!(
        ". {} passed; {} failed; {} ignored; 0 measured; {} filtered out; finished in {:.2}s\n\n",
        report.passed.len(),
        report.failed.len(),
        report.ignored,
        tests.len() - chosen.len(),
        started.elapsed().as_secs_f64()
    ));
    if report.terse && chosen.len() == 1 && report.ignored == 1 {
        let reason = chosen[0].test.ignore_message.get();
        if !reason.is_empty() {
            report.write(&format!("test: {}, ignore_message: {reason}\n\n", chosen[0].name()));
        }
    }
    if report.failed.is_empty() { 0 } else { ERROR_EXIT_CODE }
}

/// What `--help` prints after the first line.
const HELP: &str = r#"
Options:
        --include-ignored 
                        Run ignored and not ignored tests
        --ignored       Run only ignored tests
        --force-run-in-process 
                        Forces tests to run in-process when panic=abort
        --exclude-should-panic 
                        Excludes tests marked as should_panic
        --test          Run tests and not benchmarks
        --bench         Run benchmarks instead of tests
        --list          List all tests and benchmarks
        --fail-fast     Don't start new tests after the first failure
    -h, --help          Display this message
        --logfile PATH  Write logs to the specified file (deprecated)
        --no-capture    don't capture stdout/stderr of each task, allow
                        printing directly
        --test-threads n_threads
                        Number of threads used for running tests in parallel
        --skip FILTER   Skip tests whose names contain FILTER (this flag can
                        be used multiple times)
    -q, --quiet         Display one character per test instead of one line.
                        Alias to --format=terse
        --exact         Exactly match filters rather than by substring
        --color auto|always|never
                        Configure coloring of output:
                        auto = colorize if stdout is a tty and tests are run
                        on serially (default);
                        always = always colorize output;
                        never = never colorize output;
        --format pretty|terse|json|junit
                        Configure formatting of output:
                        pretty = Print verbose output;
                        terse = Display one character per test;
                        json = Output a json document;
                        junit = Output a JUnit document
        --show-output   Show captured stdout of successful tests
    -Z unstable-options Enable nightly-only flags:
                        unstable-options = Allow use of experimental features
        --report-time   Show execution time of each test.
                        Threshold values for colorized output can be
                        configured via
                        `RUST_TEST_TIME_UNIT`, `RUST_TEST_TIME_INTEGRATION`
                        and
                        `RUST_TEST_TIME_DOCTEST` environment variables.
                        Expected format of environment variable is
                        `VARIABLE=WARN_TIME,CRITICAL_TIME`.
                        Durations must be specified in milliseconds, e.g.
                        `500,2000` means that the warn time
                        is 0.5 seconds, and the critical time is 2 seconds.
                        Not available for --format=terse
        --ensure-time   Treat excess of the test execution time limit as
                        error.
                        Threshold values for this option can be configured via
                        `RUST_TEST_TIME_UNIT`, `RUST_TEST_TIME_INTEGRATION`
                        and
                        `RUST_TEST_TIME_DOCTEST` environment variables.
                        Expected format of environment variable is
                        `VARIABLE=WARN_TIME,CRITICAL_TIME`.
                        `CRITICAL_TIME` here means the limit that should not
                        be exceeded by test.
        --shuffle       Run tests in random order
        --shuffle-seed SEED
                        Run tests in random order; seed the random number
                        generator with SEED


The FILTER string is tested against the name of all tests, and only those
tests whose names contain the filter are run. Multiple filter strings may
be passed, which will run all tests matching any of the filters.

By default, all tests are run in parallel. This can be altered with the
--test-threads flag when running tests (set it to 1).

By default, the tests are run in alphabetical order. Use --shuffle to run
the tests in random order. Pass the generated "shuffle seed" to
--shuffle-seed to run the tests in the same order again. Note that
--shuffle and --shuffle-seed do not affect whether the tests are run in
parallel.

All tests have their standard output and standard error captured by default.
This can be overridden with the --no-capture flag to a value other than "0".
Logging is not captured by default.

Test Attributes:

    `#[test]`        - Indicates a function is a test to be run. This function
                       takes no arguments.
    `#[bench]`       - Indicates a function is a benchmark to be run. This
                       function takes one argument (test::Bencher).
    `#[should_panic]` - This function (also labeled with `#[test]`) will only pass if
                        the code causes a panic (an assertion failure or panic!)
                        A message may be provided, which the failure string must
                        contain: #[should_panic(expected = "foo")].
    `#[ignore]`       - When applied to a function which is already attributed as a
                        test, then the test runner will ignore these tests during
                        normal test runs. Running with --ignored or --include-ignored will run
                        these tests."#;
