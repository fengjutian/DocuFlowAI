//! The session, end to end: a real host process, a real conversation.
//!
//! The host is the fake one that is built next to this crate: it is a program
//! of the repository, so the checks do not need Node or a real extension.
//! What is checked here is the editor's side of the conversation: the
//! handshake, the loading of an extension, the running of a command, and what
//! the host says when it misbehaves.

use std::time::{Duration, Instant};

use codeweaver_extension_host::protocol::ExtensionSpec;
use codeweaver_extension_host::{HostEvent, HostSession, LoadedExtension, Subject};

const HOST: &str = env!("CARGO_BIN_EXE_fake-extension-host");

/// Collects the events of the host until the wanted one is there.
fn wait_for<F>(session: &mut HostSession, wanted: F) -> Vec<HostEvent>
where
    F: Fn(&[HostEvent]) -> bool,
{
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen: Vec<HostEvent> = Vec::new();
    while Instant::now() < deadline {
        seen.extend(session.pump());
        if wanted(&seen) {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("nothing the host said was wanted; it said {seen:?}");
}

/// Whether one of the events is an answer about that subject.
fn answered(events: &[HostEvent], subject: &Subject) -> Option<HostEvent> {
    events.iter().find(|event| {
        matches!(
            event,
            HostEvent::Answer { subject: one, .. } if one == subject
        )
    }).cloned()
}

/// The host that is started, with the extensions that are given to it.
fn a_session(args: &[String], extensions: &[ExtensionSpec]) -> HostSession {
    HostSession::start(HOST, args, extensions, "0.10.0").expect("the fake host starts")
}

#[test]
fn the_host_says_hello_and_the_session_is_ready() {
    let mut session = a_session(&[], &[]);
    let events = wait_for(&mut session, |events| {
        answered(events, &Subject::Handshake).is_some()
    });
    let answer = answered(&events, &Subject::Handshake).expect("the host said hello");
    match answer {
        HostEvent::Answer { error, result, .. } => {
            assert!(error.is_none(), "got {error:?}");
            assert_eq!(
                result,
                Some(serde_json::json!({ "ok": true, "name": "fake", "extensions": [] })),
                "the host said what it is"
            );
        }
        other => panic!("expected an answer, got {other:?}"),
    }
    session.shutdown();
}

#[test]
fn the_host_says_which_extensions_it_was_told_about() {
    // The host is told which extensions there are when it is started: a host
    // that was not started again does not know about the extension that was
    // just installed, and the editor has to be able to see the difference.
    let mut session = a_session(
        &[],
        &[ExtensionSpec {
            id: "codeweaver.one".to_owned(),
            folder: "C:/ext/one".to_owned(),
            main: "./main.js".to_owned(),
            activation: Vec::new(),
        }],
    );
    let events = wait_for(&mut session, |events| {
        answered(events, &Subject::Handshake).is_some()
    });
    let answer = answered(&events, &Subject::Handshake).expect("the host said hello");
    match answer {
        HostEvent::Answer { result, .. } => {
            let result = result.expect("the host answered");
            assert_eq!(
                result["extensions"],
                serde_json::json!(["codeweaver.one"]),
                "the host was told about the extension"
            );
        }
        other => panic!("expected an answer, got {other:?}"),
    }
    session.shutdown();
}

#[test]
fn a_command_loads_its_extension_first_and_is_run_afterwards() {
    let mut session = a_session(&[], &[]);
    let extension = LoadedExtension::new("one", "C:/ext/one", "./main.js");
    session
        .run_command("one.go", &extension)
        .expect("the command is asked for");

    let events = wait_for(&mut session, |events| {
        answered(events, &Subject::Command("one.go".to_owned())).is_some()
    });
    let loading = answered(&events, &Subject::Activate("one".to_owned()))
        .expect("the extension was loaded");
    match loading {
        HostEvent::Answer { error, .. } => assert!(error.is_none(), "got {error:?}"),
        other => panic!("expected an answer, got {other:?}"),
    }
    let run = answered(&events, &Subject::Command("one.go".to_owned())).expect("it ran");
    match run {
        HostEvent::Answer { error, result, .. } => {
            assert!(error.is_none(), "got {error:?}");
            assert_eq!(result, Some(serde_json::json!({ "ran": "one.go" })));
        }
        other => panic!("expected an answer, got {other:?}"),
    }
    session.shutdown();
}

#[test]
fn a_command_of_an_extension_that_is_already_loaded_is_run_right_away() {
    let mut session = a_session(&[], &[]);
    let extension = LoadedExtension::new("one", "C:/ext/one", "./main.js");
    session
        .run_command("one.go", &extension)
        .expect("the command is asked for");
    wait_for(&mut session, |events| {
        answered(events, &Subject::Activate("one".to_owned())).is_some()
    });

    // The second command does not load the extension again.
    session
        .run_command("one.twice", &extension)
        .expect("the command is asked for");
    let events = wait_for(&mut session, |events| {
        answered(events, &Subject::Command("one.twice".to_owned())).is_some()
    });
    assert!(
        answered(&events, &Subject::Activate("one".to_owned())).is_none(),
        "the extension was not loaded a second time"
    );
    session.shutdown();
}

#[test]
fn the_message_of_the_host_is_a_message_for_the_person() {
    let mut session = a_session(&[], &[]);
    let events = wait_for(&mut session, |events| {
        events
            .iter()
            .any(|event| matches!(event, HostEvent::Message(_)))
    });
    let said = events
        .iter()
        .find_map(|event| match event {
            HostEvent::Message(text) => Some(text.clone()),
            _ => None,
        })
        .expect("the host said something");
    assert_eq!(said, "fake host says hello");
    session.shutdown();
}

#[test]
fn the_log_of_the_host_is_a_line_of_log() {
    let mut session = a_session(&[], &[]);
    let events = wait_for(&mut session, |events| {
        events.iter().any(|event| matches!(event, HostEvent::Log(_)))
    });
    let said = events
        .iter()
        .find_map(|event| match event {
            HostEvent::Log(text) => Some(text.clone()),
            _ => None,
        })
        .expect("the host wrote a line");
    assert_eq!(said, "fake host ready");
    session.shutdown();
}

#[test]
fn a_host_that_says_something_that_is_not_a_message_is_reported() {
    let mut session = a_session(&["--bad-line".to_owned()], &[]);
    let events = wait_for(&mut session, |events| {
        events.iter().any(|event| matches!(event, HostEvent::Broken(_)))
    });
    let said = events
        .iter()
        .find_map(|event| match event {
            HostEvent::Broken(text) => Some(text.clone()),
            _ => None,
        })
        .expect("the host said nonsense");
    assert!(said.contains("JSON"), "got {said}");
    session.shutdown();
}

#[test]
fn an_extension_that_cannot_be_loaded_says_why_the_command_did_not_run() {
    let mut session = a_session(&["--fail-activate".to_owned()], &[]);
    let extension = LoadedExtension::new("one", "C:/ext/one", "./main.js");
    session
        .run_command("one.go", &extension)
        .expect("the command is asked for");

    let events = wait_for(&mut session, |events| {
        answered(events, &Subject::Command("one.go".to_owned())).is_some()
    });
    let run = answered(&events, &Subject::Command("one.go".to_owned())).expect("it was answered");
    match run {
        HostEvent::Answer { error, .. } => {
            let error = error.expect("the command did not run");
            assert!(error.contains("没有加载起来"), "got {error}");
        }
        other => panic!("expected an answer, got {other:?}"),
    }
    session.shutdown();
}

#[test]
fn a_question_of_the_host_is_handed_over_and_answered() {
    let mut session = a_session(&["--ask-editor".to_owned()], &[]);
    let extension = LoadedExtension::new("one", "C:/ext/one", "./main.js");
    session
        .run_command("one.go", &extension)
        .expect("the command is asked for");

    // The host asks the editor something: the question comes with the
    // number it will be answered with.
    let events = wait_for(&mut session, |events| {
        events
            .iter()
            .any(|event| matches!(event, HostEvent::Asked { .. }))
    });
    let asked = events
        .iter()
        .find_map(|event| match event {
            HostEvent::Asked { id, method, .. } => Some((*id, method.clone())),
            _ => None,
        })
        .expect("the host asked something");
    assert_eq!(asked.1, "workspace/workspaceFolders");

    // The editor answers, and the answer finds its own question.
    session
        .answer(asked.0, serde_json::json!({ "folders": ["C:/work"] }))
        .expect("the answer is written");

    let events = wait_for(&mut session, |events| {
        answered(events, &Subject::Command("one.go".to_owned())).is_some()
    });
    let run = answered(&events, &Subject::Command("one.go".to_owned())).expect("it ran");
    match run {
        HostEvent::Answer { error, result, .. } => {
            assert!(error.is_none(), "got {error:?}");
            let result = result.expect("the host said what the command did");
            assert!(
                result.to_string().contains("C:/work"),
                "the answer of the editor was in what the command returned: {result}"
            );
        }
        other => panic!("expected an answer, got {other:?}"),
    }
    session.shutdown();
}

#[test]
fn a_host_that_is_gone_is_seen() {
    let mut session = a_session(&["--die".to_owned()], &[]);
    let events = wait_for(&mut session, |events| {
        events.iter().any(|event| matches!(event, HostEvent::Gone))
    });
    assert!(
        events
            .iter()
            .any(|event| matches!(event, HostEvent::Gone)),
        "the host is gone"
    );
}
