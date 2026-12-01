//! The debugger against an adapter that is real: debugpy.
//!
//! Every other check of the debugger is against the adapter of the tests,
//! and that adapter is written by the same hand as the client: it can only
//! ever agree with it. This check is against debugpy, the adapter that is
//! really used for Python, and it is the one that shows whether the editor
//! speaks the protocol the way an adapter expects.
//!
//! Two things had to be right for this to work, and both of them are things
//! the adapter of the tests could never have shown:
//!
//! - the order of the requests: the program starts before the breakpoints
//!   go, because debugpy says that it is ready only after it knows how the
//!   program is to be started;
//! - the path of the file: the adapter reads the program from the disk, and
//!   the address that the editor keeps a file under (`file:///...`) is of no
//!   use to it.
//!
//! The check needs a Python that has debugpy in it. It is not run when there
//! is none: an answer that was not looked for is not an answer.
//!
//! ```text
//! set CODEWEAVER_DEBUGPY_PYTHON=C:\...\python.exe
//! cargo test -p codeweaver-platform --test real_adapter
//! ```
//!
//! The check is run from outside the workspace: the workspace carries a low
//! integrity label, and a low integrity process cannot start the Python of
//! the machine. See `tools/dap-real-check.ps1`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use codeweaver_dap::protocol::BreakpointRequest;
use codeweaver_dap::AdapterConfig;
use codeweaver_platform::debug::{DebugState, Debugger};

/// The program that is debugged.
///
/// The breakpoint is on the third line: the program has worked the answer out
/// and is about to return it.
const PROGRAM: &str = "\
def work(value):
    total = value * 2
    return total
answer = work(21)
print(\"the program ran\", answer)
";

/// A program that comes to the same line again and again.
///
/// The breakpoint is on the third line, inside the loop: the program stops
/// there once per turn of the loop, and the number of the turn says how many
/// times the breakpoint was hit.
const LOOP: &str = "\
total = 0
for i in range(6):
    total = total + i
print(\"the program ran\", total)
";

/// The line the program stops at.
const LINE: u32 = 3;

/// The Python that has debugpy in it, when the machine has one.
fn python() -> Option<String> {
    match std::env::var("CODEWEAVER_DEBUGPY_PYTHON") {
        Ok(path) if !path.trim().is_empty() => Some(path),
        _ => {
            eprintln!(
                "BLOCKED: CODEWEAVER_DEBUGPY_PYTHON is not set; the check of the real adapter is \
                 not run at all. Run it from a copy of the test binary outside the workspace: \
                 tools\\dap-real-check.ps1"
            );
            None
        }
    }
}

/// The program that is debugged, in the folder of the crate.
///
/// The file goes into the `target` of the crate and not into the temporary
/// folder of the machine: the temporary folder is of the ordinary level, and
/// a check that runs at the low level cannot write into it.
fn write_the_program() -> PathBuf {
    write_a_program("program.py", PROGRAM)
}

/// The program with the loop, in the folder of the crate.
fn write_the_loop() -> PathBuf {
    write_a_program("loop.py", LOOP)
}

/// A program that is debugged, in the folder of the crate.
fn write_a_program(name: &str, text: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("dap-real");
    std::fs::create_dir_all(&folder).expect("the folder is made");
    let path = folder.join(name);
    std::fs::write(&path, text).expect("the program is written");
    path
}

/// The breakpoints of the editor, by the address of the file they are in.
type Breakpoints = Vec<(String, Vec<BreakpointRequest>)>;

/// Pumps the session until something is true, and gives up after a while.
fn until(
    debugger: &mut Debugger,
    breakpoints: &Breakpoints,
    what: &str,
    mut ready: impl FnMut(&Debugger) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !ready(debugger) {
        debugger.pump(breakpoints);
        assert!(
            Instant::now() < deadline,
            "the {what} did not come:\n{}",
            debugger.output.join("\n")
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What the adapter said, without the spaces.
///
/// The adapter may say a thing in pieces: what is said is put together, and
/// the spaces are of no use when what is looked for is a word.
fn said_without_spaces(debugger: &Debugger) -> String {
    debugger
        .output
        .iter()
        .flat_map(|line| line.chars())
        .filter(|character| !character.is_whitespace())
        .collect()
}

#[test]
fn the_program_stops_at_the_breakpoint_of_a_real_adapter() {
    let Some(python) = python() else {
        return;
    };
    let program = write_the_program();
    let config = AdapterConfig::new(
        python,
        vec!["-m".to_owned(), "debugpy.adapter".to_owned()],
    );
    let mut debugger = Debugger::start(&config, &program).expect("the session starts");

    // The breakpoints are given as the editor gives them: by the address of
    // the file. The session turns them into paths for the adapter.
    let breakpoints = vec![(
        codeweaver_lsp::protocol::file_uri(&program),
        vec![BreakpointRequest::every_time(LINE)],
    )];

    until(&mut debugger, &breakpoints, "stop", |debugger| {
        debugger.state == DebugState::Stopped
    });
    until(&mut debugger, &breakpoints, "stack", |debugger| {
        !debugger.frames.is_empty()
    });
    until(&mut debugger, &breakpoints, "variables", |debugger| {
        !debugger.variables.is_empty()
    });

    // The program stopped in the file that is debugged, on the line of the
    // breakpoint.
    let frame = debugger.frames.first().expect("the stack is known");
    assert_eq!(frame.line, Some(LINE), "the frame is on the breakpoint");
    let source = frame.source.as_ref().expect("the frame is in a file");
    let path = source.path.as_deref().unwrap_or_default();
    assert!(
        path.ends_with("program.py"),
        "the frame is in the program that is debugged: {path}"
    );

    // The variable of the frame is what the program had worked out.
    let total = debugger
        .variables
        .iter()
        .find(|variable| variable.name == "total")
        .expect("the variable is there");
    assert_eq!(total.value, "42", "the program worked the answer out");

    // The program runs on, and says what it has to say.
    //
    // The adapter may say it in pieces: what is said is put together, and
    // the spaces are of no use here.
    debugger
        .client
        .continue_(debugger.thread_id)
        .expect("the program runs on");
    until(&mut debugger, &breakpoints, "output", |debugger| {
        said_without_spaces(debugger).contains("theprogramran42")
    });
    until(&mut debugger, &breakpoints, "end", |debugger| {
        debugger.state == DebugState::Finished
    });

    // The talk of the adapter about itself is not for the person: the panel
    // of the debugger is not the place for the telemetry of debugpy.
    assert!(
        !debugger
            .output
            .iter()
            .any(|line| line.contains("ptvsd") || line.contains("debugpy")),
        "the panel shows only what is for the person: {:?}",
        debugger.output
    );

    debugger.client.shutdown();
}

/// The program stops at the third hit when the breakpoint says so.
///
/// This is the one thing the adapter of the tests could never show: whether a
/// real adapter works the hit condition out at all. debugpy does: the program
/// comes to the line six times, and it stops at the third one — the variable
/// of the loop says which turn it is.
#[test]
fn the_program_stops_at_the_third_hit_when_the_breakpoint_says_so() {
    let Some(python) = python() else {
        return;
    };
    let program = write_the_loop();
    let config = AdapterConfig::new(
        python,
        vec!["-m".to_owned(), "debugpy.adapter".to_owned()],
    );
    let mut debugger = Debugger::start(&config, &program).expect("the session starts");

    let breakpoints = vec![(
        codeweaver_lsp::protocol::file_uri(&program),
        vec![BreakpointRequest {
            line: LINE,
            condition: None,
            hit_condition: Some("3".to_owned()),
        }],
    )];

    until(&mut debugger, &breakpoints, "stop", |debugger| {
        debugger.state == DebugState::Stopped
    });
    until(&mut debugger, &breakpoints, "variables", |debugger| {
        !debugger.variables.is_empty()
    });

    // The turn of the loop says which hit the program stopped at: the third
    // turn is the one where `i` is 2.
    let i = debugger
        .variables
        .iter()
        .find(|variable| variable.name == "i")
        .expect("the variable of the loop is there");
    assert_eq!(
        i.value, "2",
        "the program stopped at the third hit, not at the first: {:?}",
        debugger.variables
    );

    // The program runs on, and it does not stop again: the hit condition
    // says that only the third hit stops it.
    debugger
        .client
        .continue_(debugger.thread_id)
        .expect("the program runs on");
    until(&mut debugger, &breakpoints, "end", |debugger| {
        debugger.state == DebugState::Finished
    });

    debugger.client.shutdown();
}

/// The names of the frame are offered for the debug console.
///
/// The names that are in scope are the adapter's business, and the adapter
/// only offers them when it is asked in the right way: the place of the
/// caret and the frame have to go with the question. This is the check that
/// shows the editor asks the way a real adapter expects — the adapter of the
/// tests cannot show it, because it is written by the same hand as the
/// client.
#[test]
fn the_names_of_the_frame_are_offered_for_the_console() {
    let Some(python) = python() else {
        return;
    };
    let program = write_the_program();
    let config = AdapterConfig::new(
        python,
        vec!["-m".to_owned(), "debugpy.adapter".to_owned()],
    );
    let mut debugger = Debugger::start(&config, &program).expect("the session starts");

    let breakpoints = vec![(
        codeweaver_lsp::protocol::file_uri(&program),
        vec![BreakpointRequest::every_time(LINE)],
    )];

    until(&mut debugger, &breakpoints, "stop", |debugger| {
        debugger.state == DebugState::Stopped
    });
    until(&mut debugger, &breakpoints, "stack", |debugger| {
        !debugger.frames.is_empty()
    });

    // The console asks about the word "tot": the caret is after it, and the
    // names are asked for in the frame that is picked.
    debugger
        .ask_for_completions("tot", 4)
        .expect("there is a frame to ask about")
        .expect("the question goes through");

    let deadline = Instant::now() + Duration::from_secs(60);
    let names = loop {
        let answers = debugger.drain_completions();
        if let Some(answer) = answers.into_iter().next() {
            break answer.expect("the adapter answered");
        }
        assert!(
            Instant::now() < deadline,
            "the names did not come:\n{}",
            debugger.output.join("\n")
        );
        std::thread::sleep(Duration::from_millis(50));
    };

    // The name of the variable of the frame is one of the names on offer.
    let labels: Vec<&str> = names.iter().map(|name| name.label.as_str()).collect();
    assert!(
        labels.contains(&"total"),
        "the adapter offers the names of the frame: {labels:?}"
    );

    // The word that is to be replaced is the one before the caret.
    let total = names
        .iter()
        .find(|name| name.label == "total")
        .expect("the name is there");
    assert_eq!(
        total.replaced_word(),
        Some((0, 3)),
        "the word before the caret is the one to be replaced"
    );

    debugger.client.shutdown();
}

/// The hits of a breakpoint are counted.
///
/// The adapter says which breakpoints the program stopped at, by the numbers
/// it gave them; the editor counts the hits of those breakpoints and of no
/// other. The program comes to the line six times, so the breakpoint was hit
/// six times.
#[test]
fn the_hits_of_a_breakpoint_are_counted() {
    let Some(python) = python() else {
        return;
    };
    let program = write_the_loop();
    let config = AdapterConfig::new(
        python,
        vec!["-m".to_owned(), "debugpy.adapter".to_owned()],
    );
    let mut debugger = Debugger::start(&config, &program).expect("the session starts");

    let breakpoints = vec![(
        codeweaver_lsp::protocol::file_uri(&program),
        vec![BreakpointRequest::every_time(LINE)],
    )];

    // The program is let run until it is over: it stops at the breakpoint
    // six times, and every stop is let go.
    let deadline = Instant::now() + Duration::from_secs(120);
    while debugger.state != DebugState::Finished {
        assert!(
            Instant::now() < deadline,
            "the program did not end:\n{}",
            debugger.output.join("\n")
        );
        debugger.pump(&breakpoints);
        if debugger.state == DebugState::Stopped {
            debugger
                .client
                .continue_(debugger.thread_id)
                .expect("the program runs on");
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // The breakpoint was hit once per turn of the loop.
    let counts: Vec<u64> = debugger.hit_counts().values().copied().collect();
    assert!(
        counts.contains(&6),
        "the breakpoint was hit six times: {counts:?}"
    );

    debugger.client.shutdown();
}
