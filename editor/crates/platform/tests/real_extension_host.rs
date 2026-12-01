//! The extension host against a host that is real: Node.
//!
//! Every other check of the host is against the fake host, which is a program
//! of the repository written by the same hand as the client: it can only ever
//! agree with it. This check is against the real Node host of the runtime, and
//! it is the one that shows whether the editor's side of the conversation is
//! the way a host that is really written expects it.
//!
//! Three things are checked here, and all three are things the fake host
//! could never have shown:
//!
//! - the host is a **program of another kind**: it is started by the editor
//!   as a process of its own, and it answers on its own time;
//! - the extension is **really loaded**: the host reads the file of the
//!   extension and runs it, and what the extension says comes back as a
//!   notification;
//! - the command is **really run**: the result is what the extension
//!   returned, not an echo of what was asked.
//!
//! The check needs Node and the built runtime. It is not run when there is
//! none: an answer that was not looked for is not an answer.
//!
//! ```text
//! set CODEWEAVER_EXTENSION_HOST_PROGRAM=node
//! set CODEWEAVER_EXTENSION_HOST_SCRIPT=C:\...\extension-host.js
//! cargo test -p codeweaver-platform --test real_extension_host
//! ```
//!
//! The check is run from outside the workspace: the workspace carries a low
//! integrity label, and a low integrity process cannot start the Node of the
//! machine. See `tools/extension-host-check.ps1`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use codeweaver_extensions::{Contribution, Installed, Manifest};
use codeweaver_platform::extension_host::{self, HostEvent, HostSession, Subject};

/// The program of the extension, in the folder of the extension.
///
/// The marks in it are plain words: the check looks for them in what the host
/// said, and a word is easier to look for than a sentence.
const PROGRAM: &str = r#"
export function activate(context) {
  context.registerCommand("one.go", async () => {
    context.log("EXT-LOG");
    context.showInformationMessage("EXT-MESSAGE");
    return "EXT-RESULT";
  });
}
"#;

/// The Node of the machine, when it is named.
fn node() -> Option<String> {
    match std::env::var("CODEWEAVER_EXTENSION_HOST_PROGRAM") {
        Ok(program) if !program.trim().is_empty() => Some(program),
        _ => {
            eprintln!(
                "BLOCKED: CODEWEAVER_EXTENSION_HOST_PROGRAM is not set; the check of the real host \
                 is not run at all. Run it from a copy of the test binary outside the workspace: \
                 tools\\extension-host-check.ps1"
            );
            None
        }
    }
}

/// The host of the runtime, when it is named.
fn script() -> Option<String> {
    match std::env::var("CODEWEAVER_EXTENSION_HOST_SCRIPT") {
        Ok(script) if !script.trim().is_empty() => Some(script),
        _ => {
            eprintln!(
                "BLOCKED: CODEWEAVER_EXTENSION_HOST_SCRIPT is not set; the check of the real host \
                 is not run at all. Run it from a copy of the test binary outside the workspace: \
                 tools\\extension-host-check.ps1"
            );
            None
        }
    }
}

/// Writes an extension into the folder of the crate.
///
/// The file goes into the `target` of the crate and not into the temporary
/// folder of the machine: the temporary folder is of the ordinary level, and
/// a check that runs at the low level cannot write into it.
fn write_an_extension() -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("extension-host-real")
        .join("one");
    std::fs::create_dir_all(&folder).expect("the folder is made");
    std::fs::write(folder.join("main.mjs"), PROGRAM).expect("the program is written");
    folder
}

/// The extension, as the discovery of the editor finds it.
fn the_extension(folder: &PathBuf) -> Installed {
    Installed {
        folder: folder.clone(),
        manifest: Manifest {
            name: "one".to_owned(),
            display_name: "One".to_owned(),
            version: "1.0.0".to_owned(),
            publisher: Some("codeweaver".to_owned()),
            description: None,
            main: Some("./main.mjs".to_owned()),
            engines: ">=0.10.0".to_owned(),
            activation: vec!["onCommand:one.go".to_owned()],
            commands: vec![Contribution {
                command: "one.go".to_owned(),
                title: "Run one".to_owned(),
            }],
        },
        enabled: true,
    }
}

/// Pumps the session until something is true, and gives up after a while.
fn until<F>(session: &mut HostSession, what: &str, mut ready: F) -> Vec<HostEvent>
where
    F: FnMut(&[HostEvent]) -> bool,
{
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut seen: Vec<HostEvent> = Vec::new();
    while Instant::now() < deadline {
        seen.extend(session.pump());
        if ready(&seen) {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the {what} did not come: {seen:?}");
}

/// The answer of the host to a request, when it is there.
fn answer<'a>(events: &'a [HostEvent], subject: &Subject) -> Option<&'a HostEvent> {
    events.iter().find(|event| {
        matches!(
            event,
            HostEvent::Answer { subject: one, .. } if one == subject
        )
    })
}

#[test]
fn a_real_host_loads_a_real_extension_and_runs_its_command() {
    let (Some(node), Some(script)) = (node(), script()) else {
        return;
    };
    let folder = write_an_extension();
    let installed = the_extension(&folder);

    // The editor's own way of knowing the extensions: the commands come from
    // the manifest, the host is told which extensions are on.
    let commands = extension_host::commands_of(std::slice::from_ref(&installed));
    assert_eq!(commands.len(), 1, "the extension has one command");
    let command = &commands[0];
    assert_eq!(command.id, "one.go");
    assert!(command.runnable, "the extension has a program");

    let specs = extension_host::specs_of(std::slice::from_ref(&installed));
    let mut session = HostSession::start(
        &node,
        &[script],
        &specs,
        "0.10.0",
    )
    .expect("the real host starts");

    // The handshake is answered by the real host.
    let events = until(&mut session, "handshake", |events| {
        answer(events, &Subject::Handshake).is_some()
    });
    let handshake = answer(&events, &Subject::Handshake).expect("the host said hello");
    match handshake {
        HostEvent::Answer { error, .. } => assert!(error.is_none(), "got {error:?}"),
        other => panic!("expected an answer, got {other:?}"),
    }

    // The command of the extension is run: the host loads the extension
    // first, and the command runs after it.
    let extension = extension_host::loaded_of(std::slice::from_ref(&installed), &command.extension_id)
        .expect("the extension is there");
    session
        .run_command(&command.id, &extension)
        .expect("the command is asked for");

    let events = until(&mut session, "the command", |events| {
        answer(events, &Subject::Command("one.go".to_owned())).is_some()
    });
    let loading = answer(&events, &Subject::Activate("codeweaver.one".to_owned()))
        .expect("the extension was loaded");
    match loading {
        HostEvent::Answer { error, result, .. } => {
            assert!(error.is_none(), "got {error:?}");
            let result = result.as_ref().expect("the host said what it loaded");
            assert!(
                result.to_string().contains("one.go"),
                "the host named the command it got: {result}"
            );
        }
        other => panic!("expected an answer, got {other:?}"),
    }

    let run = answer(&events, &Subject::Command("one.go".to_owned())).expect("it ran");
    match run {
        HostEvent::Answer { error, result, .. } => {
            assert!(error.is_none(), "got {error:?}");
            let result = result.as_ref().expect("the host said what the command did");
            assert!(
                result.to_string().contains("EXT-RESULT"),
                "the result is what the extension returned: {result}"
            );
        }
        other => panic!("expected an answer, got {other:?}"),
    }

    // What the extension said comes back as notifications: a line of log and
    // a message for the person.
    let said: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(text) => Some(text.clone()),
            HostEvent::Message(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        said.iter().any(|text| text.contains("EXT-LOG")),
        "the log of the extension came back: {said:?}"
    );
    assert!(
        said.iter().any(|text| text.contains("EXT-MESSAGE")),
        "the message of the extension came back: {said:?}"
    );

    session.shutdown();
}
