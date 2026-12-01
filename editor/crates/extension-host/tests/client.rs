//! The conversation with a host, end to end.
//!
//! The host is the fake one that is built next to this crate: it is a program
//! of the repository, so the checks do not need Node or a real extension.

use std::time::{Duration, Instant};

use codeweaver_extension_host::protocol::{
    self, ACTIVATE, EXECUTE_COMMAND, INITIALIZE, Message, Response, activate_params,
    execute_params, initialize_params,
};
use codeweaver_extension_host::Client;
use serde_json::json;

const HOST: &str = env!("CARGO_BIN_EXE_fake-extension-host");

/// Waits for an answer with that number, and returns it.
fn wait_for_answer(client: &mut Client, id: u64) -> Response {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen: Vec<String> = Vec::new();
    while Instant::now() < deadline {
        for message in client.drain() {
            match message {
                Ok(Message::Response(response)) if response.id == id => return response,
                Ok(other) => seen.push(format!("{other:?}")),
                Err(error) => panic!("the host said something that is not a message: {error}"),
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no answer to {id}; the host said {seen:?}");
}

#[test]
fn the_host_is_asked_to_initialize_and_answers() {
    let mut client = Client::start(HOST, &[]).expect("the fake host starts");
    let id = client
        .request(INITIALIZE, initialize_params("0.9.0", &[]))
        .expect("the request is written");
    let answer = wait_for_answer(&mut client, id);
    assert!(answer.error.is_none(), "got {answer:?}");
    assert_eq!(
        answer.result,
        Some(json!({ "ok": true, "name": "fake", "extensions": [] }))
    );
    client.shutdown();
}

#[test]
fn a_command_of_an_extension_is_run_by_the_host() {
    let mut client = Client::start(HOST, &[]).expect("the fake host starts");
    let initialize = client
        .request(INITIALIZE, initialize_params("0.9.0", &[]))
        .expect("the request is written");
    wait_for_answer(&mut client, initialize);

    let id = client
        .request(EXECUTE_COMMAND, execute_params("one.go", json!([1, 2])))
        .expect("the request is written");
    let answer = wait_for_answer(&mut client, id);
    assert_eq!(answer.result, Some(json!({ "ran": "one.go" })));
    client.shutdown();
}

#[test]
fn an_extension_is_loaded_by_the_host() {
    let mut client = Client::start(HOST, &[]).expect("the fake host starts");
    let id = client
        .request(ACTIVATE, activate_params("one", "C:/ext/one", "./main.js"))
        .expect("the request is written");
    let answer = wait_for_answer(&mut client, id);
    assert!(answer.error.is_none(), "got {answer:?}");
    assert_eq!(answer.result, Some(json!({
        "ok": true,
        "extension": "one",
        "commands": [],
    })));
    client.shutdown();
}

#[test]
fn a_method_the_host_does_not_know_is_an_error() {
    let mut client = Client::start(HOST, &[]).expect("the fake host starts");
    let id = client
        .request("noSuchMethod", json!({}))
        .expect("the request is written");
    let answer = wait_for_answer(&mut client, id);
    let error = answer.error.expect("the host says no");
    assert_eq!(error.code, -32601);
    assert!(error.message.contains("noSuchMethod"), "got {error:?}");
    client.shutdown();
}

#[test]
fn a_log_line_of_the_host_is_a_notification() {
    let mut client = Client::start(HOST, &[]).expect("the fake host starts");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut said = Vec::new();
    while Instant::now() < deadline {
        for message in client.drain() {
            match message {
                Ok(Message::Notification(notification)) if notification.method == protocol::LOG => {
                    said.push(protocol::text_of(&notification).unwrap_or_default());
                }
                Ok(_) => {}
                Err(error) => panic!("{error}"),
            }
        }
        if !said.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(said, ["fake host ready"]);
    client.shutdown();
}

#[test]
fn a_host_that_dies_at_once_is_seen() {
    let mut client = Client::start(HOST, &["--die".to_owned()]).expect("the fake host starts");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut stopped = false;
    while Instant::now() < deadline {
        if !client.is_running() {
            stopped = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(stopped, "the host is gone");
    client.kill();
}

#[test]
fn a_line_that_is_not_a_message_is_reported() {
    let mut client =
        Client::start(HOST, &["--bad-line".to_owned()]).expect("the fake host starts");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut errors = Vec::new();
    while Instant::now() < deadline {
        for message in client.drain() {
            if let Err(error) = message {
                errors.push(error);
            }
        }
        if !errors.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        errors.iter().any(|error| error.contains("JSON")),
        "got {errors:?}"
    );
    client.shutdown();
}
