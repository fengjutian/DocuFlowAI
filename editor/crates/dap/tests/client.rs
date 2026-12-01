//! The client against a debug adapter that is not real.
//!
//! The fake adapter answers the handshake, keeps the breakpoints it is told
//! about, and runs a program that stops at the first one. These tests are
//! about the wire: the frames, the order of the messages and the text that
//! arrives.
//!
//! The bodies of the Debug Adapter Protocol keep the list they carry under a
//! name of its own — `breakpoints`, `stackFrames`, `scopes` and `variables` —
//! so the client has to dig the list out of the body of the answer.

use std::time::{Duration, Instant};

use codeweaver_dap::handshake::Handshake;
use codeweaver_dap::protocol::{BreakpointRequest, LaunchRequest};
use codeweaver_dap::{AdapterConfig, Client, DapEvent};

/// Starts the fake adapter and says hello to it.
fn client() -> Client {
    let config = AdapterConfig::new(env!("CARGO_BIN_EXE_fake-dap-adapter"), Vec::new());
    let client = Client::start(&config).expect("the adapter starts");
    client.initialize().expect("the handshake goes through");
    client
}

/// Starts the fake adapter, sets a breakpoint, and starts the program.
fn running_client() -> Client {
    let client = client();
    client
        .set_breakpoints("/tmp/main.rs", &[7])
        .expect("the breakpoints go through");
    client
        .configuration_done()
        .expect("the setup goes through");
    client
        .launch(&LaunchRequest::new("main"))
        .expect("the program starts");
    client
}

/// Waits for something to happen, and gives up after a while.
fn wait_for<T>(mut action: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(value) = action() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "the debug adapter did not answer in time"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The events of the client, until one of them is the one that is waited for.
fn events_until(client: &Client, wanted: impl Fn(&DapEvent) -> bool) -> Vec<DapEvent> {
    let mut found = Vec::new();
    wait_for(|| {
        for event in client.drain_events() {
            found.push(event);
        }
        found.iter().any(&wanted).then(|| found.clone())
    })
}

#[test]
fn the_client_says_hello_and_the_adapter_answers() {
    let client = client();
    wait_for(|| client.is_ready().then_some(()));

    assert!(client.is_ready());
    assert!(client.is_running());

    // The adapter says that it is ready for the breakpoints.
    let events = events_until(&client, |event| matches!(event, DapEvent::Initialized));
    assert!(events.contains(&DapEvent::Initialized));
}

/// Runs a session in the order of the handshake, the way the editor does.
///
/// The order is: the hello, the program, the breakpoints, and then the end
/// of the setup. The adapter of the tests answers the hello right away, but
/// the program starts before the breakpoints go, and debugpy wants it that
/// way.
fn session_in_the_order_of_the_handshake() -> Client {
    let config = AdapterConfig::new(env!("CARGO_BIN_EXE_fake-dap-adapter"), Vec::new());
    let client = Client::start(&config).expect("the adapter starts");
    let mut handshake = Handshake::new();
    let launch = LaunchRequest::new("main");
    let breakpoints = vec![(
        "/tmp/main.rs".to_owned(),
        vec![BreakpointRequest::every_time(7)],
    )];

    client
        .send_step(&handshake.first())
        .expect("the hello goes through");

    // The adapter answered the hello: the program starts.
    wait_for(|| (!client.drain_hello().is_empty()).then_some(()));
    for step in handshake.after_the_hello(&launch, &breakpoints) {
        client.send_step(&step).expect("the step goes through");
    }

    // The adapter is ready: the breakpoints go.
    let mut events = Vec::new();
    wait_for(|| {
        events.extend(client.drain_events());
        events
            .iter()
            .any(|event| matches!(event, DapEvent::Initialized))
            .then_some(())
    });
    for step in handshake.when_it_is_ready(&breakpoints) {
        client.send_step(&step).expect("the step goes through");
    }
    client
}

#[test]
fn the_session_runs_in_the_order_of_the_handshake() {
    let client = session_in_the_order_of_the_handshake();

    // The program stops at the breakpoint that was asked for.
    let events = events_until(&client, |event| {
        matches!(event, DapEvent::Stopped { .. })
    });
    assert!(
        events.contains(&DapEvent::Stopped {
            reason: "breakpoint".to_owned(),
            thread_id: 1,
            all_threads_stopped: true,
            hit_breakpoint_ids: Vec::new(),
        }),
        "the program stops at the breakpoint: {events:?}"
    );

    // The adapter says that the breakpoint is where it was asked for.
    let answer = wait_for(|| {
        let mut answers = client.drain_breakpoints();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let breakpoints = answer.expect("the adapter answered");
    assert_eq!(breakpoints.len(), 1);
    assert!(breakpoints[0].verified);
    assert_eq!(breakpoints[0].line, Some(7));
}

#[test]
fn the_stack_of_the_program_that_stopped_in_the_order_of_the_handshake_is_known() {
    let client = session_in_the_order_of_the_handshake();
    events_until(&client, |event| matches!(event, DapEvent::Stopped { .. }));

    client.stack_trace(1).expect("the request goes through");
    let answer = wait_for(|| {
        let mut answers = client.drain_stack_traces();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let frames = answer.expect("the adapter answered");
    // The frame is on the line of the breakpoint: the breakpoints were in
    // place before the program began.
    assert_eq!(frames[0].line, Some(7));
}

#[test]
fn a_breakpoint_is_placed_where_it_was_asked_for() {
    let client = client();
    client
        .set_breakpoints("/tmp/main.rs", &[7])
        .expect("the breakpoints go through");

    let answer = wait_for(|| {
        let mut answers = client.drain_breakpoints();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let breakpoints = answer.expect("the adapter answered");
    assert_eq!(breakpoints.len(), 1);
    assert!(breakpoints[0].verified);
    assert_eq!(breakpoints[0].line, Some(7));
}

#[test]
fn the_condition_of_a_breakpoint_reaches_the_adapter() {
    let client = client();
    client
        .set_breakpoints_with_conditions(
            "/tmp/main.rs",
            &[
                BreakpointRequest {
                    line: 7,
                    condition: Some("count > 3".to_owned()),
                    hit_condition: None,
                },
                BreakpointRequest::every_time(9),
            ],
        )
        .expect("the breakpoints go through");

    let answer = wait_for(|| {
        let mut answers = client.drain_breakpoints();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let breakpoints = answer.expect("the adapter answered");
    assert_eq!(breakpoints.len(), 2);
    assert_eq!(breakpoints[0].line, Some(7));
    assert!(
        breakpoints[0]
            .message
            .as_deref()
            .is_some_and(|message| message.contains("count > 3")),
        "the adapter was told the condition: {:?}",
        breakpoints[0].message
    );
    assert!(
        breakpoints[1].message.is_none(),
        "a breakpoint without a condition has none: {:?}",
        breakpoints[1].message
    );
}

#[test]
fn the_hit_condition_of_a_breakpoint_reaches_the_adapter() {
    let client = client();
    client
        .set_breakpoints_with_conditions(
            "/tmp/main.rs",
            &[BreakpointRequest {
                line: 7,
                condition: None,
                hit_condition: Some("3".to_owned()),
            }],
        )
        .expect("the breakpoints go through");

    let answer = wait_for(|| {
        let mut answers = client.drain_breakpoints();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let breakpoints = answer.expect("the adapter answered");
    assert_eq!(breakpoints.len(), 1);
    assert!(
        breakpoints[0]
            .message
            .as_deref()
            .is_some_and(|message| message.contains("第 3 次才停")),
        "the adapter was told the hit condition: {:?}",
        breakpoints[0].message
    );
}

#[test]
fn an_expression_is_worth_what_the_adapter_says() {
    let client = client();
    client
        .evaluate("count + 1", 1)
        .expect("the expression goes through");

    let answer = wait_for(|| {
        let mut answers = client.drain_evaluations();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let value = answer.expect("the adapter answered");
    assert_eq!(value.result, "42");
    assert_eq!(value.type_.as_deref(), Some("i32"));
    assert_eq!(value.line("count + 1"), "count + 1: i32 = 42");
}

#[test]
fn an_expression_the_adapter_refuses_is_an_error() {
    let client = client();
    // The adapter looks at the expression: an empty one is refused. That is
    // how the contract proves that the expression was sent at all.
    client.evaluate("", 1).expect("the request goes through");

    let answer = wait_for(|| {
        let mut answers = client.drain_evaluations();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let error = answer.expect_err("the adapter refused");
    assert!(
        error.to_string().contains("empty"),
        "the reason has to be said out loud: {error}"
    );
}

#[test]
fn the_names_the_adapter_offers_arrive() {
    let client = client();
    // The adapter refuses a question without the place of the caret and
    // without the frame: so an answer at all means that both went with it.
    client
        .completions("tot", 4, 1)
        .expect("the question goes through");

    let answer = wait_for(|| {
        let mut answers = client.drain_completions();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let names = answer.expect("the adapter answered");
    assert_eq!(names.len(), 1, "only the names that fit the word: {names:?}");
    assert_eq!(names[0].label, "total");
    assert_eq!(names[0].kind.as_deref(), Some("field"));
    // The word that is to be replaced is the one before the caret.
    assert_eq!(names[0].replaced_word(), Some((0, 3)));
}

#[test]
fn the_names_replace_the_word_they_are_asked_about() {
    let client = client();
    // The word is in the middle of the line: the place of the word is where
    // the word begins, and it is as long as the word.
    client
        .completions("x = tot", 8, 1)
        .expect("the question goes through");

    let answer = wait_for(|| {
        let mut answers = client.drain_completions();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let names = answer.expect("the adapter answered");
    assert_eq!(names[0].label, "total");
    assert_eq!(names[0].replaced_word(), Some((4, 3)));
}

#[test]
fn only_the_names_that_fit_the_word_are_offered() {
    let client = client();
    client.completions("c", 2, 1).expect("the question goes through");

    let answer = wait_for(|| {
        let mut answers = client.drain_completions();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let names = answer.expect("the adapter answered");
    let labels: Vec<&str> = names.iter().map(|name| name.label.as_str()).collect();
    assert_eq!(labels, ["count"], "only the names that fit the word");
}

#[test]
fn the_program_stops_at_the_breakpoint() {
    let client = running_client();

    let events = events_until(&client, |event| {
        matches!(event, DapEvent::Stopped { .. })
    });
    let stopped = events
        .iter()
        .find_map(|event| match event {
            DapEvent::Stopped {
                reason, thread_id, ..
            } => Some((reason.clone(), *thread_id)),
            _ => None,
        })
        .expect("the program stopped");
    assert_eq!(stopped.0, "breakpoint");
    assert_eq!(stopped.1, 1);
}

#[test]
fn the_stack_of_the_stopped_program_is_known() {
    let client = running_client();
    events_until(&client, |event| matches!(event, DapEvent::Stopped { .. }));

    client.stack_trace(1).expect("the request goes through");
    let answer = wait_for(|| {
        let mut answers = client.drain_stack_traces();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let frames = answer.expect("the adapter answered");
    // The stack has more than one frame: the editor shows the whole stack.
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].name, "main");
    // The frame is on the line of the breakpoint.
    assert_eq!(frames[0].line, Some(7));
    assert_eq!(frames[1].name, "helper");
    assert_eq!(frames[2].name, "outer");
    // The caller is in another file: the editor has to be able to open the
    // file of a frame.
    assert_eq!(
        frames[1]
            .source
            .as_ref()
            .and_then(|source| source.path.as_deref()),
        Some("/tmp/helper.rs")
    );
    // Every frame has a number of its own: the variables are asked for by
    // it.
    assert_ne!(frames[0].id, frames[1].id);
    assert_ne!(frames[1].id, frames[2].id);
}

#[test]
fn the_variables_of_the_frame_are_known() {
    let client = running_client();
    events_until(&client, |event| matches!(event, DapEvent::Stopped { .. }));

    client.scopes(1).expect("the request goes through");
    let answer = wait_for(|| {
        let mut answers = client.drain_scopes();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let (frame_id, scopes) = answer.expect("the adapter answered");
    // The answer says the frame the groups belong to.
    assert_eq!(frame_id, 1);
    assert_eq!(scopes.len(), 1);
    assert_eq!(scopes[0].variables_reference, 101);

    client
        .variables(1, scopes[0].variables_reference)
        .expect("the request goes through");
    let answer = wait_for(|| {
        let mut answers = client.drain_variables();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let (frame_id, variables) = answer.expect("the adapter answered");
    // The answer says the frame the variables belong to.
    assert_eq!(frame_id, 1);
    assert_eq!(variables.len(), 2);
    assert_eq!(variables[0].name, "count");
    assert_eq!(variables[0].value, "3");
    assert_eq!(variables[0].type_.as_deref(), Some("i32"));
    assert_eq!(variables[1].name, "name");
    assert_eq!(variables[1].value, "greeting");
}

#[test]
fn the_variables_of_another_frame_are_known() {
    let client = running_client();
    events_until(&client, |event| matches!(event, DapEvent::Stopped { .. }));

    // The second frame of the stack has variables of its own.
    client.scopes(2).expect("the request goes through");
    let answer = wait_for(|| {
        let mut answers = client.drain_scopes();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let (frame_id, scopes) = answer.expect("the adapter answered");
    assert_eq!(frame_id, 2);
    assert_eq!(scopes[0].variables_reference, 102);

    client
        .variables(2, scopes[0].variables_reference)
        .expect("the request goes through");
    let answer = wait_for(|| {
        let mut answers = client.drain_variables();
        (!answers.is_empty()).then(|| answers.remove(0))
    });
    let (frame_id, variables) = answer.expect("the adapter answered");
    assert_eq!(frame_id, 2);
    assert_eq!(variables[0].name, "total");
    assert_eq!(variables[0].value, "6");
}

#[test]
fn the_output_of_the_program_arrives() {
    let client = running_client();

    let events = events_until(&client, |event| matches!(event, DapEvent::Output { .. }));
    let output = events
        .iter()
        .find_map(|event| match event {
            DapEvent::Output { category, text } => Some((category.clone(), text.clone())),
            _ => None,
        })
        .expect("the program said something");
    assert_eq!(output.0, "stdout");
    assert!(output.1.contains("the program started"), "{}", output.1);
}

#[test]
fn the_session_ends_when_the_program_is_terminated() {
    let client = running_client();
    client.terminate().expect("the session ends");

    let events = events_until(&client, |event| {
        matches!(event, DapEvent::Terminated)
    });
    assert!(events.contains(&DapEvent::Terminated));
}
