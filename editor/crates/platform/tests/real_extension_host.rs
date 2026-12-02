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

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use codeweaver_extensions::{Contribution, Installed, Manifest};
use codeweaver_platform::extension_host::{self, HostEvent, HostSession, Subject};

/// The program of the extension, in the folder of the extension.
///
/// The marks in it are plain words: the check looks for them in what the host
/// said, and a word is easier to look for than a sentence.
///
/// The command **asks the editor** for the roots of the workspace and for the
/// text of a file, and it **makes the editor do** three things: replace the
/// selection of the file that is open, write a file, and change the text of
/// **another** file. The answers have to find their own questions, and the
/// things the editor is asked to do are answered too — otherwise the extension
/// waits for ever.
const PROGRAM: &str = r#"
export function activate(context) {
  context.registerCommand("one.go", async () => {
    const folders = await context.workspaceFolders();
    const file = await context.readFile(context.extensionPath + "/notes.txt");
    await context.replaceSelection("EXT-REPLACED");
    await context.writeFile(context.extensionPath + "/written.txt", "EXT-WRITTEN");
    await context.editFile(context.extensionPath + "/other.txt", [
      { startLine: 1, startColumn: 1, endLine: 1, endColumn: 6, text: "EXT-EDITED" }
    ]);
    await context.setViewItems("one.panel", [
      { title: "EXT-ROW", detail: "EXT-DETAIL" }
    ]);
    context.log("EXT-LOG");
    context.showInformationMessage("EXT-MESSAGE");
    return "EXT-RESULT folders=" + folders.join(",") + " text=" + file.text.trim();
  });
}
"#;

/// The notes the extension reads.
const NOTES: &str = "the notes of the check\n";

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
    std::fs::write(folder.join("notes.txt"), NOTES).expect("the notes are written");
    folder
}

/// The extension, as the discovery of the editor finds it.
fn the_extension(folder: &Path) -> Installed {
    Installed {
        folder: folder.to_path_buf(),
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
            views: Vec::new(),
            menus: Vec::new(),
        },
        enabled: true,
    }
}

/// Pumps the session until something is true, and gives up after a while.
///
/// The host may ask the editor something while the command is running. Those
/// questions are answered here — the check plays the part of the editor, the
/// way the window does in the editor itself.
fn until<F>(session: &mut HostSession, what: &str, mut ready: F) -> Vec<HostEvent>
where
    F: FnMut(&[HostEvent]) -> bool,
{
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut seen: Vec<HostEvent> = Vec::new();
    let mut answered: std::collections::BTreeSet<u64> = std::collections::BTreeSet::new();
    while Instant::now() < deadline {
        seen.extend(session.pump());
        for event in &seen {
            let HostEvent::Asked { id, method, params } = event else {
                continue;
            };
            if !answered.insert(*id) {
                continue;
            }
            let answer = match method.as_str() {
                "workspace/workspaceFolders" => {
                    session.answer(*id, serde_json::json!({ "folders": ["C:/work"] }))
                }
                "workspace/readFile" => {
                    let path = params
                        .get("path")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default();
                    session.answer(*id, serde_json::json!({ "path": path, "text": NOTES }))
                }
                // The editor is asked to do something: it does it and says
                // that it did.
                "editor/replaceSelection" => {
                    session.answer(*id, serde_json::json!({ "ok": true }))
                }
                "workspace/writeFile" => {
                    session.answer(*id, serde_json::json!({ "ok": true }))
                }
                // The editor is asked to change the text of another file.
                "workspace/editFile" => {
                    session.answer(*id, serde_json::json!({ "ok": true }))
                }
                // The editor is asked to put rows into a view of the side bar.
                "view/setItems" => {
                    session.answer(*id, serde_json::json!({ "ok": true }))
                }
                other => session.refuse(*id, -32601, &format!("没有这个方法：{other}")),
            };
            answer.expect("the answer is written");
        }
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
            let said = result.to_string();
            assert!(
                said.contains("EXT-RESULT"),
                "the result is what the extension returned: {said}"
            );
            // The extension asked the editor for the roots of the workspace,
            // and the answer it got is the one the editor gave.
            assert!(
                said.contains("C:/work"),
                "the answer of the editor was in what the command returned: {said}"
            );
            // The extension asked the editor for the text of a file, and the
            // answer it got is the text of the file.
            assert!(
                said.contains("the notes of the check"),
                "the text of the file was in what the command returned: {said}"
            );
        }
        other => panic!("expected an answer, got {other:?}"),
    }

    // The extension made the editor do two things, and the editor was asked
    // to do them with the right words.
    let changes: Vec<(String, String)> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Asked { method, params, .. } => {
                let text = params
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                Some((method.clone(), text))
            }
            _ => None,
        })
        .collect();
    assert!(
        changes
            .iter()
            .any(|(method, text)| method == "editor/replaceSelection" && text == "EXT-REPLACED"),
        "the editor was asked to replace the selection: {changes:?}"
    );
    assert!(
        changes
            .iter()
            .any(|(method, text)| method == "workspace/writeFile" && text == "EXT-WRITTEN"),
        "the editor was asked to write the file: {changes:?}"
    );

    // The editor was asked to change the text of **another** file: the file,
    // the line and the columns of the change are all said.
    let asked_to_edit: Vec<&serde_json::Value> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Asked { method, params, .. } if method == "workspace/editFile" => {
                Some(params)
            }
            _ => None,
        })
        .collect();
    assert_eq!(asked_to_edit.len(), 1, "the editor was asked once");
    let params = asked_to_edit[0];
    assert!(
        params["path"]
            .as_str()
            .unwrap_or_default()
            .ends_with("other.txt"),
        "the editor was asked about the other file: {params}"
    );
    let edits = params["edits"].as_array().expect("the changes are there");
    assert_eq!(edits.len(), 1, "there is one change");
    assert_eq!(edits[0]["startLine"], 1);
    assert_eq!(edits[0]["startColumn"], 1);
    assert_eq!(edits[0]["endLine"], 1);
    assert_eq!(edits[0]["endColumn"], 6);
    assert_eq!(edits[0]["text"], "EXT-EDITED");

    // The editor was asked to put rows into a view of the side bar: the view
    // and the rows are all said.
    let asked_to_fill: Vec<&serde_json::Value> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Asked { method, params, .. } if method == "view/setItems" => Some(params),
            _ => None,
        })
        .collect();
    assert_eq!(asked_to_fill.len(), 1, "the editor was asked once");
    let params = asked_to_fill[0];
    assert_eq!(params["view"].as_str(), Some("one.panel"));
    let items = params["items"].as_array().expect("the rows are there");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["title"], "EXT-ROW");
    assert_eq!(items[0]["detail"], "EXT-DETAIL");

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

/// An extension that was **installed** is really loaded by the real host.
///
/// The check above writes the extension into a folder by hand. This one goes
/// through the way the editor installs one: the folder is copied into the
/// extensions folder, and what the editor hands to the host is what the
/// discovery finds there. A manifest that the install path reads is a
/// manifest that the real host is told about.
#[test]
fn an_installed_extension_is_really_loaded_and_its_command_really_runs() {
    let (Some(node), Some(script)) = (node(), script()) else {
        return;
    };

    // The extension, in a folder of its own, with the manifest in it.
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("extension-host-real-install-source")
        .join("one");
    std::fs::create_dir_all(&source).expect("the folder is made");
    std::fs::write(source.join("main.mjs"), PROGRAM).expect("the program is written");
    std::fs::write(source.join("notes.txt"), NOTES).expect("the notes are written");
    std::fs::write(
        source.join("extension.json"),
        r#"{ "name": "one", "displayName": "One", "version": "1.0.0",
             "publisher": "codeweaver", "main": "./main.mjs",
             "engines": { "codeweaver": ">=0.10.0" },
             "activationEvents": ["onCommand:one.go"],
             "contributes": { "commands": [
                { "command": "one.go", "title": "Run one" }
             ] } }"#,
    )
    .expect("the manifest is written");

    // It is installed the way the editor installs it: the folder is copied
    // into the extensions folder of the user.
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("extension-host-real-installed");
    let _ = std::fs::remove_dir_all(&target);
    let installed = codeweaver_extensions::install(&source, &target, &[])
        .expect("the extension is installed");
    assert_eq!(installed.manifest.id(), "codeweaver.one");
    assert!(
        installed.folder.join("main.mjs").is_file(),
        "the program came along with the manifest"
    );

    // What the editor tells the host is what the install path produced.
    let commands = extension_host::commands_of(std::slice::from_ref(&installed));
    assert_eq!(commands.len(), 1, "the installed extension has one command");
    let command = &commands[0];
    assert_eq!(command.id, "one.go");
    assert!(command.runnable, "the installed extension has a program");

    let specs = extension_host::specs_of(std::slice::from_ref(&installed));
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].folder, installed.folder.display().to_string());

    let mut session = HostSession::start(&node, &[script], &specs, "0.10.0")
        .expect("the real host starts");
    let events = until(&mut session, "handshake", |events| {
        answer(events, &Subject::Handshake).is_some()
    });
    match answer(&events, &Subject::Handshake).expect("the host said hello") {
        HostEvent::Answer { error, .. } => assert!(error.is_none(), "got {error:?}"),
        other => panic!("expected an answer, got {other:?}"),
    }

    // The command of the installed extension really runs.
    let extension = extension_host::loaded_of(std::slice::from_ref(&installed), &command.extension_id)
        .expect("the extension is there");
    session
        .run_command(&command.id, &extension)
        .expect("the command is asked for");
    let events = until(&mut session, "the command", |events| {
        answer(events, &Subject::Command("one.go".to_owned())).is_some()
    });
    let run = answer(&events, &Subject::Command("one.go".to_owned())).expect("it ran");
    match run {
        HostEvent::Answer { error, result, .. } => {
            assert!(error.is_none(), "got {error:?}");
            let said = result
                .as_ref()
                .expect("the host said what the command did")
                .to_string();
            assert!(
                said.contains("EXT-RESULT"),
                "the result is what the installed extension returned: {said}"
            );
        }
        other => panic!("expected an answer, got {other:?}"),
    }

    session.shutdown();
}
