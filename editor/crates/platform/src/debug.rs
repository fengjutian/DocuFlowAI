//! The debugger: the breakpoints, the session and the panel.
//!
//! The editor talks to a debug adapter over the Debug Adapter Protocol. The
//! adapter is a program of its own: it starts the program that is being
//! debugged, stops it at the breakpoints, and says what the variables of a
//! frame are.
//!
//! The editor never waits for the adapter: the events are read once per
//! frame, the way the output of the agent and of a task is read.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};

use codeweaver_dap::handshake::{Handshake, Step};
use codeweaver_dap::protocol::{CompletionItem, LaunchRequest, StackFrame, Variable};
use codeweaver_dap::{AdapterConfig, Client, DapError, DapEvent};
use codeweaver_text::{Anchor, Buffer};

/// A breakpoint as the adapter is told about it.
///
/// The line the program is to stop at, and what has to be true for it to
/// stop there.
pub use codeweaver_dap::protocol::BreakpointRequest;

/// The height of the panel of the debugger.
pub const DEBUG_PANEL_HEIGHT: f32 = 220.0;
/// The height of one row of the panel.
const ROW_HEIGHT: f32 = 18.0;
/// The place of the title of the panel, from the top of it.
const TITLE_TOP: f32 = 8.0;
/// The place of the headings of the two columns, from the top of the panel.
const HEADING_TOP: f32 = 32.0;
/// The place of the first row of the two columns, from the top of the panel.
const ROW_TOP: f32 = 50.0;
/// The place of the column of the stack, from the left of the window.
const STACK_LEFT: f32 = 12.0;
/// The width of the column of the stack.
const STACK_WIDTH: f32 = 300.0;
/// The place of the column of the variables, from the left of the window.
const VARIABLE_LEFT: f32 = 328.0;
/// How many frames are shown at once.
const SHOWN_FRAMES: usize = 4;
/// How many variables are shown at once.
const SHOWN_VARIABLES: usize = 6;

/// What the debugger is doing now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DebugState {
    /// There is no session.
    #[default]
    Idle,
    /// The adapter is starting and the program has not begun yet.
    Starting,
    /// The program is running.
    Running,
    /// The program is stopped and waits for a step.
    Stopped,
    /// The session is over.
    Finished,
}

impl DebugState {
    /// What the state is, in words.
    pub fn text(&self) -> &'static str {
        match self {
            DebugState::Idle => "没有调试",
            DebugState::Starting => "正在起调试会话",
            DebugState::Running => "程序在跑",
            DebugState::Stopped => "停住了",
            DebugState::Finished => "调试结束了",
        }
    }
}

/// Which way the program walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugStep {
    /// One line, without going into what it calls.
    Over,
    /// One line, into what it calls.
    In,
    /// Until the frame it is in is over.
    Out,
}

/// The breakpoints of the editor.
///
/// The breakpoints belong to the files and not to the session: they are
/// there whether a session is running or not.
///
/// Every breakpoint of an open file also has a *place*: an anchor in the
/// buffer of that file. The anchor follows the text, so a breakpoint that
/// was above a line that was added moves down with the text it is on. A
/// breakpoint that kept its number would be on the wrong line.
#[derive(Clone, Debug, Default)]
pub struct Breakpoints {
    files: BTreeMap<String, BTreeSet<u32>>,
    /// The place of every breakpoint, by the file and the line it is on.
    places: BTreeMap<String, BTreeMap<u32, Anchor>>,
    /// The condition of every breakpoint, by the file and the line it is on.
    ///
    /// A condition says what has to be true for the program to stop there.
    /// A breakpoint without one stops the program every time it comes to that
    /// line.
    conditions: BTreeMap<String, BTreeMap<u32, String>>,
    /// How many times the program has to come to that line before it stops
    /// there, by the file and the line it is on.
    ///
    /// This is the *hit condition*: it is not a condition. A condition says
    /// **what** has to be true, a hit condition says **which time** it stops.
    /// The two are kept apart: setting one does not take the other away.
    hit_conditions: BTreeMap<String, BTreeMap<u32, String>>,
    /// How many times the program has stopped at every breakpoint, by the file
    /// and the line it is on.
    ///
    /// The count belongs to the session: a new session starts the counting
    /// again, and a breakpoint that is taken away takes its count with it.
    hit_counts: BTreeMap<String, BTreeMap<u32, u64>>,
}

impl Breakpoints {
    /// Puts a breakpoint on a line, or takes the one that is there away.
    ///
    /// Whether there is a breakpoint on the line now is said back: the
    /// window draws what the editor says.
    pub fn toggle(&mut self, uri: &str, line: u32) -> bool {
        let lines = self.files.entry(uri.to_owned()).or_default();
        if lines.remove(&line) {
            if lines.is_empty() {
                self.files.remove(uri);
            }
            // A breakpoint that is gone takes its condition with it: the
            // condition belongs to the breakpoint.
            self.forget_the_condition(uri, line);
            // The hit condition and the count belong to the breakpoint too.
            self.forget_the_hit_condition(uri, line);
            self.forget_the_hit_count(uri, line);
            false
        } else {
            lines.insert(line);
            true
        }
    }

    /// The condition of the breakpoint of a line, when it has one.
    pub fn condition_of(&self, uri: &str, line: u32) -> Option<&str> {
        self.conditions
            .get(uri)
            .and_then(|conditions| conditions.get(&line))
            .map(String::as_str)
    }

    /// Gives a condition to the breakpoint of a line, or takes it away.
    ///
    /// An empty condition is no condition: the breakpoint stops the program
    /// every time it comes to that line.
    pub fn set_condition(&mut self, uri: &str, line: u32, condition: Option<&str>) {
        let condition = condition.map(str::trim).filter(|text| !text.is_empty());
        match condition {
            Some(text) => {
                self.conditions
                    .entry(uri.to_owned())
                    .or_default()
                    .insert(line, text.to_owned());
            }
            None => self.forget_the_condition(uri, line),
        }
    }

    /// Takes the condition of the breakpoint of a line away.
    fn forget_the_condition(&mut self, uri: &str, line: u32) {
        let Some(conditions) = self.conditions.get_mut(uri) else {
            return;
        };
        conditions.remove(&line);
        if conditions.is_empty() {
            self.conditions.remove(uri);
        }
    }

    /// How many times the program has to come to that line before it stops
    /// there, when the breakpoint says so.
    pub fn hit_condition_of(&self, uri: &str, line: u32) -> Option<&str> {
        self.hit_conditions
            .get(uri)
            .and_then(|conditions| conditions.get(&line))
            .map(String::as_str)
    }

    /// Says how many times the program has to come to that line before it
    /// stops there, or takes that away.
    ///
    /// An empty hit condition is no hit condition: the breakpoint stops the
    /// program every time it comes to that line.
    pub fn set_hit_condition(&mut self, uri: &str, line: u32, hit_condition: Option<&str>) {
        let hit_condition = hit_condition.map(str::trim).filter(|text| !text.is_empty());
        match hit_condition {
            Some(text) => {
                self.hit_conditions
                    .entry(uri.to_owned())
                    .or_default()
                    .insert(line, text.to_owned());
            }
            None => self.forget_the_hit_condition(uri, line),
        }
    }

    /// Takes the hit condition of the breakpoint of a line away.
    fn forget_the_hit_condition(&mut self, uri: &str, line: u32) {
        let Some(conditions) = self.hit_conditions.get_mut(uri) else {
            return;
        };
        conditions.remove(&line);
        if conditions.is_empty() {
            self.hit_conditions.remove(uri);
        }
    }

    /// How many times the program has stopped at the breakpoint of a line.
    pub fn hit_count_of(&self, uri: &str, line: u32) -> Option<u64> {
        self.hit_counts
            .get(uri)
            .and_then(|counts| counts.get(&line))
            .copied()
    }

    /// Says how many times the program has stopped at the breakpoint of a line.
    pub fn set_hit_count(&mut self, uri: &str, line: u32, count: u64) {
        self.hit_counts
            .entry(uri.to_owned())
            .or_default()
            .insert(line, count);
    }

    /// Takes the count of the breakpoint of a line away.
    fn forget_the_hit_count(&mut self, uri: &str, line: u32) {
        let Some(counts) = self.hit_counts.get_mut(uri) else {
            return;
        };
        counts.remove(&line);
        if counts.is_empty() {
            self.hit_counts.remove(uri);
        }
    }

    /// Forgets the counts of every breakpoint.
    ///
    /// The counts belong to the session: a new session starts the counting
    /// again, even though the breakpoints are still there.
    pub fn forget_the_hit_counts(&mut self) {
        self.hit_counts.clear();
    }

    /// The conditions of the breakpoints of a file, by the line they are on.
    pub fn conditions_of(&self, uri: &str) -> BTreeMap<u32, String> {
        self.conditions.get(uri).cloned().unwrap_or_default()
    }

    /// The breakpoints of a file with their conditions.
    ///
    /// This is what the adapter is told: the line the program is to stop at,
    /// what has to be true for it to stop there, and how many times it has to
    /// come to that line before it stops there.
    pub fn with_conditions_of(&self, uri: &str) -> Vec<BreakpointRequest> {
        let conditions = self.conditions_of(uri);
        let hit_conditions = self.hit_conditions_of(uri);
        self.lines_of(uri)
            .into_iter()
            .map(|line| BreakpointRequest {
                line,
                condition: conditions.get(&line).cloned(),
                hit_condition: hit_conditions.get(&line).cloned(),
            })
            .collect()
    }

    /// The hit conditions of the breakpoints of a file, by the line they are on.
    pub fn hit_conditions_of(&self, uri: &str) -> BTreeMap<u32, String> {
        self.hit_conditions.get(uri).cloned().unwrap_or_default()
    }

    /// Every file that has breakpoints, with their conditions.
    pub fn all_with_conditions(&self) -> Vec<(String, Vec<BreakpointRequest>)> {
        self.all()
            .into_iter()
            .map(|(uri, lines)| {
                let conditions = self.conditions_of(&uri);
                let hit_conditions = self.hit_conditions_of(&uri);
                let breakpoints = lines
                    .into_iter()
                    .map(|line| BreakpointRequest {
                        line,
                        condition: conditions.get(&line).cloned(),
                        hit_condition: hit_conditions.get(&line).cloned(),
                    })
                    .collect();
                (uri, breakpoints)
            })
            .collect()
    }

    /// The lines of the breakpoints of a file.
    pub fn lines_of(&self, uri: &str) -> Vec<u32> {
        self.files
            .get(uri)
            .map(|lines| lines.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Every file that has breakpoints, and the lines of them.
    pub fn all(&self) -> Vec<(String, Vec<u32>)> {
        self.files
            .iter()
            .map(|(uri, lines)| (uri.clone(), lines.iter().copied().collect()))
            .collect()
    }

    /// How many breakpoints there are.
    pub fn len(&self) -> usize {
        self.files.values().map(|lines| lines.len()).sum()
    }

    /// Whether there are no breakpoints at all.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Remembers where the breakpoint of a line is.
    ///
    /// The place is an anchor in the buffer of the file: it follows the text
    /// when the file changes.
    pub fn remember(&mut self, uri: &str, line: u32, anchor: Anchor) {
        self.places
            .entry(uri.to_owned())
            .or_default()
            .insert(line, anchor);
    }

    /// Forgets the place of the breakpoint of a line.
    ///
    /// The anchor is given back so that the buffer of the file can let it
    /// go.
    pub fn forget(&mut self, uri: &str, line: u32) -> Option<Anchor> {
        let places = self.places.get_mut(uri)?;
        let anchor = places.remove(&line);
        if places.is_empty() {
            self.places.remove(uri);
        }
        anchor
    }

    /// Forgets the places of the breakpoints of a file.
    ///
    /// The anchors of a file that was closed died with its buffer; when the
    /// file is opened again, its breakpoints get new ones.
    pub fn forget_the_places(&mut self, uri: &str) {
        self.places.remove(uri);
    }

    /// Moves the breakpoints of a file to the lines the text is on now.
    ///
    /// Returns whether a breakpoint moved.
    pub fn follow(&mut self, uri: &str, buffer: &Buffer) -> bool {
        let Some(places) = self.places.remove(uri) else {
            // No breakpoint of this file follows the text.
            return false;
        };
        // The lines that are not tracked stay where they are: a breakpoint of
        // a file that is not open has no text to follow.
        let mut lines = self.files.get(uri).cloned().unwrap_or_default();
        let mut moved = false;
        let mut next = BTreeMap::new();
        // The condition belongs to the breakpoint: it goes where the
        // breakpoint goes.
        let mut next_conditions = self.conditions.get(uri).cloned().unwrap_or_default();
        // The hit condition belongs to the breakpoint: it goes where the
        // breakpoint goes.
        let mut next_hit_conditions = self.hit_conditions.get(uri).cloned().unwrap_or_default();
        // The count does **not** go with it: a breakpoint that moved is a
        // breakpoint at another place, and the program has not stopped there
        // yet.
        let mut counts = self.hit_counts.get(uri).cloned().unwrap_or_default();
        for (line, anchor) in &places {
            // The anchor knows where the text is; the line is where that
            // text is.
            let now = match buffer.resolve_anchor(anchor) {
                Some(offset) => buffer.line_of_offset(offset.as_usize()) as u32 + 1,
                // The anchor is gone: the line the breakpoint was on is the
                // best that is left of it.
                None => *line,
            };
            if now != *line {
                moved = true;
                lines.remove(line);
                lines.insert(now);
                if let Some(condition) = next_conditions.remove(line) {
                    next_conditions.insert(now, condition);
                }
                if let Some(hit_condition) = next_hit_conditions.remove(line) {
                    next_hit_conditions.insert(now, hit_condition);
                }
                counts.remove(line);
            }
            next.insert(now, *anchor);
        }
        self.files.insert(uri.to_owned(), lines);
        self.places.insert(uri.to_owned(), next);
        if next_conditions.is_empty() {
            self.conditions.remove(uri);
        } else {
            self.conditions.insert(uri.to_owned(), next_conditions);
        }
        if next_hit_conditions.is_empty() {
            self.hit_conditions.remove(uri);
        } else {
            self.hit_conditions.insert(uri.to_owned(), next_hit_conditions);
        }
        if counts.is_empty() {
            self.hit_counts.remove(uri);
        } else {
            self.hit_counts.insert(uri.to_owned(), counts);
        }
        moved
    }
}

/// A breakpoint as the window draws it.
///
/// The window draws the breakpoints of the file that is on screen in its
/// margin. A breakpoint with a condition is drawn in another colour: it is
/// another kind of breakpoint, and the person has to see which one it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakpointMark {
    /// The line the breakpoint is on.
    pub line: u32,
    /// Whether the breakpoint has a condition.
    pub conditional: bool,
    /// How many times the program has stopped at this breakpoint.
    ///
    /// The count is of the session: a new session counts from the start.
    pub hit_count: Option<u64>,
}

/// The debug session.
pub struct Debugger {
    /// The connection to the adapter.
    pub client: Client,
    /// The order of the requests of the session.
    ///
    /// The order is the business of the handshake; the session only says
    /// when each step is due.
    handshake: Handshake,
    /// What the adapter is told when the program starts.
    launch: LaunchRequest,
    /// What the session is doing.
    pub state: DebugState,
    /// The thread the program is on.
    pub thread_id: i64,
    /// What the adapter has said, the oldest first.
    pub output: Vec<String>,
    /// The variables of the frame the program is stopped in.
    pub variables: Vec<Variable>,
    /// The name of the frame the variables belong to.
    pub frame: Option<String>,
    /// The number of the frame the variables belong to.
    ///
    /// An expression is asked about in a frame: without its number the
    /// adapter does not know what the variables of the expression are.
    pub frame_id: Option<i64>,
    /// The frames of the stack, the top one first.
    ///
    /// The stack is read again every time the program stops: the program
    /// walks on, and the stack it is in is another one.
    pub frames: Vec<StackFrame>,
    /// Which frame of the stack is picked, counted from the top one.
    ///
    /// The variables that are shown are the ones of the frame that is
    /// picked, and an expression is asked about in it.
    pub selected_frame: usize,
    /// The expressions that were asked about and have no answer yet.
    ///
    /// The answer of the adapter does not carry the expression, so the
    /// editor keeps it: the answer has to be said with what was asked.
    pub evaluating: Vec<String>,
    /// The program that is being debugged.
    pub program: String,
    /// The numbers the adapter gave the breakpoints, and where they are.
    ///
    /// The adapter says which breakpoints the program stopped at by their
    /// numbers, and the numbers are the ones it gave when the breakpoints
    /// were set. The editor counts the hits of the breakpoints those numbers
    /// belong to, and of no other.
    breakpoint_ids: HashMap<i64, (String, u32)>,
    /// How many times the program has stopped at every breakpoint.
    ///
    /// The key is the file (as the adapter writes it) and the line.
    hit_counts: HashMap<(String, u32), u64>,
    /// The files the breakpoints were asked about, in the order they were
    /// asked.
    ///
    /// The answer of the adapter comes back with the breakpoints of one file.
    /// Which file that is, the answer says it when the adapter says it; when
    /// it does not, this list says it.
    asked_files: VecDeque<String>,
}

impl Debugger {
    /// Starts the adapter and says hello to it.
    ///
    /// The program starts once the adapter has answered the hello, and the
    /// breakpoints go once the adapter has said that it is ready for them.
    /// That is the order of VS Code, and the one debugpy wants.
    pub fn start(config: &AdapterConfig, program: &Path) -> Result<Self, DapError> {
        let launch = LaunchRequest::new(path_for_the_adapter(program));
        // The program is started in the folder it is in: a program that
        // looks for its own files finds them there.
        let launch = match program.parent() {
            Some(folder) => launch.in_folder(path_for_the_adapter(folder)),
            None => launch,
        };
        Self::start_with(config, launch)
    }

    /// Starts the adapter with a request that is already written.
    ///
    /// The request comes from the configurations of the project when there
    /// are any: it says what the program is, the arguments it is started
    /// with, and the folder it is started in.
    pub fn start_with(config: &AdapterConfig, launch: LaunchRequest) -> Result<Self, DapError> {
        let client = Client::start(config)?;
        // The hello is the first step of the handshake: the order of the
        // steps is the business of the handshake, not of the session.
        let handshake = Handshake::new();
        client.send_step(&handshake.first())?;
        let program = launch.program.clone();
        Ok(Debugger {
            client,
            handshake: Handshake::new(),
            launch,
            state: DebugState::Starting,
            thread_id: 0,
            output: Vec::new(),
            variables: Vec::new(),
            frame: None,
            frame_id: None,
            frames: Vec::new(),
            selected_frame: 0,
            evaluating: Vec::new(),
            program,
            breakpoint_ids: HashMap::new(),
            hit_counts: HashMap::new(),
            asked_files: VecDeque::new(),
        })
    }

    /// How many times the program has stopped at every breakpoint.
    ///
    /// The key is the file (as the adapter writes it) and the line.
    pub fn hit_counts(&self) -> &HashMap<(String, u32), u64> {
        &self.hit_counts
    }

    /// Counts one hit of the breakpoint with that number.
    ///
    /// A number the editor does not know is a breakpoint of somebody else:
    /// there is nothing to count, and nothing is said about it.
    fn count_the_hit(&mut self, id: i64) {
        let Some((path, line)) = self.breakpoint_ids.get(&id).cloned() else {
            return;
        };
        let count = self.hit_counts.entry((path, line)).or_insert(0);
        *count += 1;
    }

    /// Collects what the adapter has said, and sends what is due.
    ///
    /// The adapter talks on a thread of its own, so what it says is
    /// collected once per frame, the way the output of the task is.
    ///
    /// The breakpoints are the ones the editor has at this moment, by the
    /// address of the file they are in.
    pub fn pump(&mut self, breakpoints: &[(String, Vec<BreakpointRequest>)]) -> bool {
        let mut changed = false;
        // The adapter is given the paths of the files: it reads them from
        // the disk, and an address of the editor is of no use to it.
        let files = for_the_adapter(breakpoints);

        // The adapter answered the hello: the program starts.
        //
        // The program starts before the breakpoints go: an adapter that is
        // to be told where the breakpoints are needs to know how the
        // program is started first.
        for answer in self.client.drain_hello() {
            changed = true;
            match answer {
                Ok(_) => {
                    let steps = self.handshake.after_the_hello(&self.launch, &files);
                    self.send_steps(&steps);
                }
                Err(error) => self.push_output(&format!("适配器没有答应：{error}")),
            }
        }

        // What the adapter says about the breakpoints it was told.
        //
        // The answer of the adapter is where a condition it does not accept
        // is said out loud: a condition that is swallowed is a condition the
        // person never learns about.
        //
        // The answer is read **before** the events: it is the answer that
        // says which number the adapter gave each breakpoint, and the events
        // that come later say which of those numbers the program stopped at.
        // Reading them the other way round loses the hits that come in the
        // same turn as the answer.
        for answer in self.client.drain_breakpoints() {
            match answer {
                Ok(breakpoints) => {
                    let asked = self.asked_files.pop_front();
                    // The numbers the adapter gives now, and where the
                    // breakpoints they belong to are.
                    let mut fresh: Vec<(i64, String, u32)> = Vec::new();
                    for breakpoint in breakpoints {
                        // The file the breakpoint is in: the answer says it
                        // when the adapter says it, and the file that was
                        // asked about when it does not.
                        let path = breakpoint
                            .source
                            .as_ref()
                            .and_then(|source| source.path.clone())
                            .or(asked.clone());
                        if let (Some(id), Some(path), Some(line)) =
                            (breakpoint.id, path, breakpoint.line)
                        {
                            fresh.push((id, path, line));
                        }
                        if let Some(message) = breakpoint.message {
                            self.push_output(&format!("断点：{message}"));
                        }
                    }
                    // The numbers of the breakpoints of this file are new
                    // ones: the old numbers are of breakpoints that are not
                    // there any more, and a hit of one of them would be
                    // counted on a breakpoint that is not there.
                    let mut files: Vec<String> =
                        fresh.iter().map(|(_, path, _)| path.clone()).collect();
                    if let Some(asked) = asked {
                        files.push(asked);
                    }
                    for file in files {
                        self.breakpoint_ids.retain(|_, (other, _)| other != &file);
                    }
                    for (id, path, line) in fresh {
                        self.breakpoint_ids.insert(id, (path, line));
                    }
                }
                Err(error) => self.push_output(&format!("断点放不下：{error}")),
            }
        }

        for event in self.client.drain_events() {
            changed = true;
            match event {
                DapEvent::Initialized => {
                    // The adapter is ready: the breakpoints go, and then
                    // everything is set up.
                    if files.is_empty() {
                        self.push_output("一个断点都没有，程序不会停");
                    }
                    let steps = self.handshake.when_it_is_ready(&files);
                    self.send_steps(&steps);
                }
                DapEvent::Stopped {
                    thread_id,
                    hit_breakpoint_ids,
                    ..
                } => {
                    self.thread_id = thread_id;
                    self.state = DebugState::Stopped;
                    // The program says which breakpoints it stopped at, by
                    // the numbers the adapter gave them: the hits of those
                    // and of no other are counted.
                    for id in hit_breakpoint_ids {
                        self.count_the_hit(id);
                    }
                    self.variables.clear();
                    self.frame = None;
                    self.frame_id = None;
                    // The stack of the program is read again: the program
                    // walked on, and the stack it is in is another one.
                    self.frames.clear();
                    self.selected_frame = 0;
                    if let Err(error) = self.client.stack_trace(thread_id) {
                        self.push_output(&format!("栈帧读不到：{error}"));
                    }
                }
                DapEvent::Continued { .. } => {
                    self.state = DebugState::Running;
                }
                DapEvent::Output { text, .. } => self.push_output(&text),
                DapEvent::Breakpoint {
                    reason,
                    verified,
                    line,
                    message,
                    hit_count,
                } => {
                    // The adapter says what it thinks of the breakpoint: a
                    // condition it does not accept is said out loud, not
                    // swallowed.
                    let place = line
                        .map(|line| format!("第 {line} 行"))
                        .unwrap_or_else(|| "有一处".to_owned());
                    // Why the adapter is talking about the breakpoint at all.
                    let what = match reason.as_str() {
                        "new" => "新放下的",
                        "changed" => "变了",
                        "removed" => "没了",
                        _ => "",
                    };
                    if let Some(message) = message {
                        self.push_output(&format!("{place}的断点：{message}"));
                    } else if !verified {
                        self.push_output(&format!("{place}的断点放不下"));
                    } else if let Some(count) = hit_count {
                        // The adapter sometimes says how many times the
                        // breakpoint was hit. The editor counts the hits by
                        // itself, and the adapter's word is the truth when it
                        // says one.
                        self.push_output(&format!("{place}的断点被命中 {count} 次"));
                    } else if !what.is_empty() {
                        self.push_output(&format!("{place}的断点{what}"));
                    }
                }
                DapEvent::Terminated => {
                    self.state = DebugState::Finished;
                    self.push_output("调试结束了");
                }
                DapEvent::Exited { code } => {
                    self.state = DebugState::Finished;
                    self.push_output(&format!("程序退出了，退出码 {code}"));
                }
                DapEvent::Disconnected { reason } => {
                    self.state = DebugState::Finished;
                    self.push_output(&reason);
                }
            }
        }

        // What the adapter says about the worth of an expression.
        //
        // The answer does not carry the expression, so the one that was
        // asked is taken off the list of the ones that are waiting.
        for answer in self.client.drain_evaluations() {
            let expression = self.evaluating.pop().unwrap_or_default();
            match answer {
                Ok(value) => self.push_output(&value.line(&expression)),
                Err(error) => self.push_output(&format!("{expression} 求不了：{error}")),
            }
        }

        // The frames of the stack, and then the variables of the frame that
        // is picked.
        for answer in self.client.drain_stack_traces() {
            match answer {
                Ok(frames) => {
                    self.frames = frames;
                    self.selected_frame = 0;
                    match self.frames.first() {
                        Some(frame) => {
                            self.frame = Some(frame.name.clone());
                            // The number of the frame is kept: an
                            // expression is asked about in a frame.
                            self.frame_id = Some(frame.id);
                            if let Err(error) = self.client.scopes(frame.id) {
                                self.push_output(&format!("变量读不到：{error}"));
                            }
                        }
                        None => {
                            self.frame = None;
                            self.frame_id = None;
                        }
                    }
                }
                Err(error) => self.push_output(&format!("栈帧读不到：{error}")),
            }
        }
        for answer in self.client.drain_scopes() {
            match answer {
                Ok((frame_id, scopes)) => {
                    // The groups of a frame that is not the one on the
                    // screen are of no use: the frame was picked again
                    // while the answer was on its way.
                    if !the_answer_is_about_this_frame(frame_id, self.frame_id) {
                        continue;
                    }
                    // The variables of the frame are cleared before its
                    // groups are asked for: the groups of a frame come one
                    // after another, and they are all shown.
                    self.variables.clear();
                    for scope in &scopes {
                        if let Err(error) =
                            self.client.variables(frame_id, scope.variables_reference)
                        {
                            self.push_output(&format!("变量读不到：{error}"));
                        }
                    }
                }
                Err(error) => self.push_output(&format!("变量读不到：{error}")),
            }
        }
        for answer in self.client.drain_variables() {
            match answer {
                Ok((frame_id, variables)) => {
                    // The variables of a frame that is not the one on the
                    // screen would say something that is not true.
                    if the_answer_is_about_this_frame(frame_id, self.frame_id) {
                        // A frame may have more than one group of variables
                        // (局部变量、参数、全局变量): they are all shown,
                        // not only the last one that came.
                        self.variables.extend(variables);
                    }
                }
                Err(error) => self.push_output(&format!("变量读不到：{error}")),
            }
        }
        changed
    }

    /// Tells the adapter that a breakpoint changed.
    ///
    /// The adapter is given the path of the file: it reads the file from
    /// the disk, and an address of the editor is of no use to it.
    pub fn tell_about_the_breakpoints(
        &mut self,
        uri: &str,
        breakpoints: &[BreakpointRequest],
    ) {
        let Some(path) = codeweaver_lsp::protocol::uri_to_path(uri) else {
            self.push_output(&format!("{uri} 不是编辑器能写的文件，断点放不了"));
            return;
        };
        let path = path_for_the_adapter(&path);
        // The file is remembered: the answer of the adapter comes back with
        // the breakpoints of one file, and the answer does not always say
        // which file it is about.
        self.asked_files.push_back(path.clone());
        if let Err(error) = self
            .client
            .set_breakpoints_with_conditions(&path, breakpoints)
        {
            self.push_output(&format!("断点放不下：{error}"));
        }
    }

    /// Sends the steps of the handshake.
    fn send_steps(&mut self, steps: &[Step]) {
        let mut errors = Vec::new();
        for step in steps {
            // The file the breakpoints are asked about is remembered: the
            // answer of the adapter comes back with the breakpoints of one
            // file, and the answer does not always say which file it is
            // about.
            if let Step::SetBreakpoints { path, .. } = step {
                self.asked_files.push_back(path.clone());
            }
            if let Err(error) = self.client.send_step(step) {
                errors.push(error.to_string());
            }
        }
        for error in errors {
            self.push_output(&format!("请求没有过去：{error}"));
        }
    }

    /// Picks a frame of the stack.
    ///
    /// The variables of the frame are asked for again: the variables of one
    /// frame are not the variables of another, and the ones that are on
    /// screen belong to the frame that was picked before.
    ///
    /// Returns whether the frame was picked: a frame that is already the one
    /// that is shown is not picked again.
    pub fn select_frame(&mut self, index: usize) -> bool {
        let Some((id, name)) = pick_frame(&self.frames, index) else {
            return false;
        };
        if self.selected_frame == index {
            return false;
        }
        self.selected_frame = index;
        self.frame = Some(name);
        self.frame_id = Some(id);
        // The variables of the frame that was picked before are of no use
        // now: they would say something that is not true any more.
        self.variables.clear();
        if let Err(error) = self.client.scopes(id) {
            self.push_output(&format!("变量读不到：{error}"));
        }
        true
    }

    /// Asks the adapter what names it offers for the text of the console.
    ///
    /// The names that are in scope are the adapter's business: it is the one
    /// that knows the language of the program.
    ///
    /// Nothing means there is nothing to ask about: the stack has not been
    /// read yet, and there is no scope to ask in. The names of a frame that
    /// is not there are the names of nowhere.
    pub fn ask_for_completions(&mut self, text: &str, column: u32) -> Option<Result<(), DapError>> {
        let frame_id = self.frame_id?;
        Some(self.client.completions(text, column, frame_id))
    }

    /// The answers of the requests for the names that are on offer.
    pub fn drain_completions(&self) -> Vec<Result<Vec<CompletionItem>, DapError>> {
        self.client.drain_completions()
    }

    /// Says what the adapter has said.
    ///
    /// The text of the adapter may hold many lines, and the panel shows one
    /// line at a time.
    pub fn push_output(&mut self, text: &str) {
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            self.output.push(line.to_owned());
        }
        // The panel shows the last lines only: the output of a long session
        // must not grow without end.
        let limit = 500;
        if self.output.len() > limit {
            self.output.drain(..self.output.len() - limit);
        }
    }
}

/// The path of a file, as the adapter is to read it.
///
/// The adapter reads the file of the program from the disk: it is given the
/// path of the file and not the address that the editor keeps it under.
///
/// The path is written the way the system writes it, so that the adapter and
/// the editor are talking about the same file.
pub fn path_for_the_adapter(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text.into_owned()
    }
}

/// The files that have breakpoints, as the adapter is to be told about them.
///
/// The addresses of the editor are turned into paths: the adapter reads the
/// files from the disk, and an address of the editor is of no use to it.
fn for_the_adapter(
    breakpoints: &[(String, Vec<BreakpointRequest>)],
) -> Vec<(String, Vec<BreakpointRequest>)> {
    breakpoints
        .iter()
        .filter_map(|(uri, list)| {
            let path = codeweaver_lsp::protocol::uri_to_path(uri)?;
            Some((path_for_the_adapter(&path), list.clone()))
        })
        .collect()
}

/// The file and the line a frame is in.
///
/// The adapter may say the file as an address (`file:///C:/work/main.rs`) or
/// as a path (`C:\work\main.rs`): both are understood, because the editor
/// has to be able to open the file of a frame.
///
/// There is no place to go to when the frame has no file or no line: the
/// adapter did not say where the program is.
pub fn place_of(frame: &StackFrame) -> Option<(PathBuf, u32)> {
    let source = frame.source.as_ref()?;
    let said = source.path.as_deref()?;
    let path = if said.starts_with("file://") {
        codeweaver_lsp::protocol::uri_to_path(said)?
    } else {
        PathBuf::from(said)
    };
    let line = frame.line?;
    Some((path, line))
}

/// Whether the answer of the adapter is about the frame that is on the
/// screen.
///
/// The answer of a frame that was picked again while the answer was on its
/// way is of no use: the variables of a frame that is not on the screen
/// would be put on the screen.
pub fn the_answer_is_about_this_frame(answer: i64, shown: Option<i64>) -> bool {
    shown == Some(answer)
}

/// Picks a frame of the stack.
///
/// The frame that is picked is the one whose variables are shown, and the
/// one an expression is asked about in: the number of the frame and its name
/// are what is needed for both.
pub fn pick_frame(frames: &[StackFrame], index: usize) -> Option<(i64, String)> {
    let frame = frames.get(index)?;
    Some((frame.id, frame.name.clone()))
}

/// The frame under a point of the window, when there is one.
///
/// The frames of the stack are in the column on the left of the panel: a
/// click on one of them picks that frame.
///
/// The point is in the pixels of the window, and the size is the size of
/// the window.
pub fn frame_at(
    point: codeweaver_render::Point,
    size: codeweaver_render::Size,
    frames: usize,
) -> Option<usize> {
    if point.x < STACK_LEFT || point.x > STACK_LEFT + STACK_WIDTH {
        return None;
    }
    let top = size.height - crate::layout::STATUS_BAR_HEIGHT - DEBUG_PANEL_HEIGHT + ROW_TOP;
    if point.y < top {
        return None;
    }
    let row = ((point.y - top) / ROW_HEIGHT).floor();
    if row < 0.0 {
        return None;
    }
    let index = row as usize;
    // Only the frames that are on the screen can be picked: a frame that is
    // below the last one that is shown is not there to be picked.
    (index < frames.min(SHOWN_FRAMES)).then_some(index)
}

/// The panel of the debugger, as the window draws it.
pub struct DebugPanel<'a> {
    /// What the session is doing.
    pub state: DebugState,
    /// What the adapter has said.
    pub output: &'a [String],
    /// The variables of the frame that is picked.
    pub variables: &'a [Variable],
    /// The name of the frame the variables belong to.
    pub frame: Option<&'a str>,
    /// The frames of the stack, the top one first.
    pub frames: &'a [StackFrame],
    /// Which frame of the stack is picked, counted from the top one.
    pub selected_frame: usize,
    /// The program that is being debugged.
    pub program: &'a str,
}

/// Draws the panel of the debugger.
///
/// The panel is at the bottom of the window, under the text of the document.
///
/// It has two columns: the stack of the program on the left, and the
/// variables of the frame that is picked on the right. What the adapter said
/// is under both of them.
pub fn draw_panel(
    scene: &mut codeweaver_render::FrameScene,
    viewport: codeweaver_render::Rect,
    size: codeweaver_render::Size,
    panel: &DebugPanel<'_>,
) {
    use codeweaver_render::{Color, Rect, TextFamily, TextStyle};

    let rect = Rect::new(
        0.0,
        size.height - crate::layout::STATUS_BAR_HEIGHT - DEBUG_PANEL_HEIGHT,
        size.width,
        DEBUG_PANEL_HEIGHT,
    );
    scene.push_quad(rect, Color::rgb(0.055, 0.063, 0.082), viewport);
    scene.push_quad(
        Rect::new(rect.origin.x, rect.origin.y, rect.size.width, 1.0),
        Color::rgb(0.16, 0.18, 0.22),
        viewport,
    );

    // What the session is doing.
    let title = format!("调试 · {} · {}", panel.program, panel.state.text());
    scene.push_text(
        title,
        Rect::new(
            rect.origin.x + 12.0,
            rect.origin.y + TITLE_TOP,
            (rect.size.width - 24.0).max(1.0),
            20.0,
        ),
        TextStyle {
            clip: viewport,
            color: Color::rgb(0.72, 0.78, 0.88),
            font_size: 13.0,
            line_height: 18.0,
            family: TextFamily::SansSerif,
        },
    );

    // How many rows the two columns take: what the adapter said goes under
    // the taller one of them.
    let mut rows = 0;

    if panel.state == DebugState::Stopped {
        // The stack of the program.
        scene.push_text(
            "调用栈 · 双击跳到源码",
            Rect::new(
                rect.origin.x + STACK_LEFT,
                rect.origin.y + HEADING_TOP,
                STACK_WIDTH,
                20.0,
            ),
            TextStyle {
                clip: viewport,
                color: Color::rgb(0.60, 0.65, 0.74),
                font_size: 13.0,
                line_height: 18.0,
                family: TextFamily::SansSerif,
            },
        );
        let shown = panel.frames.len().min(SHOWN_FRAMES);
        for (index, frame) in panel.frames.iter().take(shown).enumerate() {
            let y = rect.origin.y + ROW_TOP + index as f32 * ROW_HEIGHT;
            if index == panel.selected_frame {
                // The frame that is picked is marked: the person has to see
                // which frame the variables on the right belong to.
                scene.push_quad(
                    Rect::new(
                        rect.origin.x + STACK_LEFT,
                        y + 2.0,
                        3.0,
                        ROW_HEIGHT - 4.0,
                    ),
                    Color::rgb(0.30, 0.58, 0.96),
                    viewport,
                );
            }
            scene.push_text(
                frame.line(),
                Rect::new(
                    rect.origin.x + STACK_LEFT + 12.0,
                    y,
                    (STACK_WIDTH - 12.0).max(1.0),
                    20.0,
                ),
                TextStyle {
                    clip: viewport,
                    color: Color::rgb(0.74, 0.80, 0.70),
                    font_size: 13.0,
                    line_height: 18.0,
                    family: TextFamily::SansSerif,
                },
            );
        }
        rows = shown;
        if panel.frames.len() > SHOWN_FRAMES {
            // The stack is deeper than the room there is: the panel says so
            // instead of keeping quiet about it.
            let more = panel.frames.len() - SHOWN_FRAMES;
            scene.push_text(
                format!("…还有 {more} 帧"),
                Rect::new(
                    rect.origin.x + STACK_LEFT + 12.0,
                    rect.origin.y + ROW_TOP + shown as f32 * ROW_HEIGHT,
                    (STACK_WIDTH - 12.0).max(1.0),
                    20.0,
                ),
                TextStyle {
                    clip: viewport,
                    color: Color::rgb(0.52, 0.57, 0.66),
                    font_size: 13.0,
                    line_height: 18.0,
                    family: TextFamily::SansSerif,
                },
            );
            rows += 1;
        }

        // The variables of the frame that is picked.
        let heading = match panel.frame {
            Some(frame) => format!("变量 · {frame}"),
            None => "变量".to_owned(),
        };
        scene.push_text(
            heading,
            Rect::new(
                rect.origin.x + VARIABLE_LEFT,
                rect.origin.y + HEADING_TOP,
                (rect.size.width - VARIABLE_LEFT - 12.0).max(1.0),
                20.0,
            ),
            TextStyle {
                clip: viewport,
                color: Color::rgb(0.60, 0.65, 0.74),
                font_size: 13.0,
                line_height: 18.0,
                family: TextFamily::SansSerif,
            },
        );
        if panel.variables.is_empty() {
            scene.push_text(
                "没有变量",
                Rect::new(
                    rect.origin.x + VARIABLE_LEFT,
                    rect.origin.y + ROW_TOP,
                    (rect.size.width - VARIABLE_LEFT - 12.0).max(1.0),
                    20.0,
                ),
                TextStyle {
                    clip: viewport,
                    color: Color::rgb(0.52, 0.57, 0.66),
                    font_size: 13.0,
                    line_height: 18.0,
                    family: TextFamily::SansSerif,
                },
            );
            rows = rows.max(1);
        } else {
            let shown = panel.variables.len().min(SHOWN_VARIABLES);
            for (index, variable) in panel.variables.iter().take(shown).enumerate() {
                scene.push_text(
                    variable.line(),
                    Rect::new(
                        rect.origin.x + VARIABLE_LEFT,
                        rect.origin.y + ROW_TOP + index as f32 * ROW_HEIGHT,
                        (rect.size.width - VARIABLE_LEFT - 12.0).max(1.0),
                        20.0,
                    ),
                    TextStyle {
                        clip: viewport,
                        color: Color::rgb(0.82, 0.86, 0.92),
                        font_size: 13.0,
                        line_height: 18.0,
                        family: TextFamily::SansSerif,
                    },
                );
            }
            rows = rows.max(shown);
            if panel.variables.len() > SHOWN_VARIABLES {
                let more = panel.variables.len() - SHOWN_VARIABLES;
                scene.push_text(
                    format!("…还有 {more} 个变量"),
                    Rect::new(
                        rect.origin.x + VARIABLE_LEFT,
                        rect.origin.y + ROW_TOP + shown as f32 * ROW_HEIGHT,
                        (rect.size.width - VARIABLE_LEFT - 12.0).max(1.0),
                        20.0,
                    ),
                    TextStyle {
                        clip: viewport,
                        color: Color::rgb(0.52, 0.57, 0.66),
                        font_size: 13.0,
                        line_height: 18.0,
                        family: TextFamily::SansSerif,
                    },
                );
                rows = rows.max(shown + 1);
            }
        }
    }

    // What the adapter has said, the newest at the bottom.
    let y = rect.origin.y + ROW_TOP + rows as f32 * ROW_HEIGHT;
    let room = ((rect.origin.y + rect.size.height - 8.0 - y) / ROW_HEIGHT).floor().max(0.0) as usize;
    let shown = panel.output.len().min(room);
    let first = panel.output.len() - shown;
    for (index, line) in panel.output.iter().skip(first).enumerate() {
        scene.push_text(
            line.clone(),
            Rect::new(
                rect.origin.x + 12.0,
                y + index as f32 * ROW_HEIGHT,
                (rect.size.width - 24.0).max(1.0),
                20.0,
            ),
            TextStyle {
                clip: viewport,
                color: Color::rgb(0.62, 0.67, 0.76),
                font_size: 13.0,
                line_height: 18.0,
                family: TextFamily::SansSerif,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use codeweaver_text::{Bias, TextEdit, TextOffset, Transaction};

    /// A buffer with three lines, and the place of the third one.
    fn buffer_of_three_lines() -> (Buffer, Anchor) {
        let mut buffer = Buffer::new("one\ntwo\nthree\n");
        let offset = buffer.line_range(2).start;
        let anchor = buffer.anchor(offset, Bias::Right);
        (buffer, anchor)
    }

    /// Puts a line at the top of the text.
    fn put_a_line_above(buffer: &mut Buffer, text: &str) {
        let version = buffer.version();
        buffer
            .apply(Transaction::new(
                version,
                vec![TextEdit::new(TextOffset(0)..TextOffset(0), text)],
            ))
            .expect("the edit fits");
    }

    #[test]
    fn a_breakpoint_follows_the_text_that_is_above_it() {
        let (mut buffer, anchor) = buffer_of_three_lines();
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 3);
        breakpoints.remember("file:///main.rs", 3, anchor);

        put_a_line_above(&mut buffer, "zero\n");

        assert!(
            breakpoints.follow("file:///main.rs", &buffer),
            "the breakpoint moved"
        );
        assert_eq!(breakpoints.lines_of("file:///main.rs"), vec![4]);
    }

    #[test]
    fn a_breakpoint_stays_when_the_text_below_it_changes() {
        let (mut buffer, anchor) = buffer_of_three_lines();
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 3);
        breakpoints.remember("file:///main.rs", 3, anchor);

        // A line is put at the end of the text.
        let version = buffer.version();
        let end = buffer.len();
        buffer
            .apply(Transaction::new(
                version,
                vec![TextEdit::new(end..end, "four\n")],
            ))
            .expect("the edit fits");

        assert!(
            !breakpoints.follow("file:///main.rs", &buffer),
            "the breakpoint did not move"
        );
        assert_eq!(breakpoints.lines_of("file:///main.rs"), vec![3]);
    }

    #[test]
    fn a_breakpoint_of_a_file_that_is_not_open_stays_where_it_is() {
        let (buffer, _anchor) = buffer_of_three_lines();
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 3);

        assert!(!breakpoints.follow("file:///main.rs", &buffer));
        assert_eq!(breakpoints.lines_of("file:///main.rs"), vec![3]);
    }

    #[test]
    fn the_place_of_a_breakpoint_is_forgotten_when_it_is_taken_away() {
        let (_buffer, anchor) = buffer_of_three_lines();
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 3);
        breakpoints.remember("file:///main.rs", 3, anchor);

        assert!(breakpoints.forget("file:///main.rs", 3).is_some());
        assert!(
            breakpoints.forget("file:///main.rs", 3).is_none(),
            "there is no place left"
        );
    }

    #[test]
    fn a_breakpoint_is_put_on_a_line_and_taken_away_again() {
        let mut breakpoints = Breakpoints::default();
        assert!(breakpoints.toggle("file:///main.rs", 7), "there is one now");
        assert_eq!(breakpoints.lines_of("file:///main.rs"), vec![7]);
        assert_eq!(breakpoints.len(), 1);

        assert!(!breakpoints.toggle("file:///main.rs", 7), "there is none now");
        assert!(breakpoints.lines_of("file:///main.rs").is_empty());
        assert!(breakpoints.is_empty());
    }

    #[test]
    fn the_breakpoints_of_two_files_are_kept_apart() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.toggle("file:///other.rs", 3);

        assert_eq!(breakpoints.lines_of("file:///main.rs"), vec![7]);
        assert_eq!(breakpoints.lines_of("file:///other.rs"), vec![3]);
        assert_eq!(breakpoints.len(), 2);

        let all = breakpoints.all();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].0, "file:///main.rs");
        assert_eq!(all[0].1, vec![7]);
    }

    #[test]
    fn a_file_without_breakpoints_has_none() {
        let breakpoints = Breakpoints::default();
        assert!(breakpoints.lines_of("file:///main.rs").is_empty());
        assert!(breakpoints.all().is_empty());
    }

    #[test]
    fn the_state_says_what_it_is_in_words() {
        assert_eq!(DebugState::Stopped.text(), "停住了");
        assert_eq!(DebugState::Running.text(), "程序在跑");
        assert_eq!(DebugState::Finished.text(), "调试结束了");
    }

    #[test]
    fn a_breakpoint_can_have_a_condition() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_condition("file:///main.rs", 7, Some("count > 3"));

        assert_eq!(
            breakpoints.condition_of("file:///main.rs", 7),
            Some("count > 3")
        );
        assert_eq!(breakpoints.conditions_of("file:///main.rs").len(), 1);
    }

    #[test]
    fn an_empty_condition_is_no_condition() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_condition("file:///main.rs", 7, Some("   "));

        assert_eq!(breakpoints.condition_of("file:///main.rs", 7), None);
        assert!(breakpoints.conditions_of("file:///main.rs").is_empty());
    }

    #[test]
    fn a_breakpoint_that_is_taken_away_takes_its_condition_with_it() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_condition("file:///main.rs", 7, Some("count > 3"));

        assert!(!breakpoints.toggle("file:///main.rs", 7));
        assert_eq!(
            breakpoints.condition_of("file:///main.rs", 7),
            None,
            "the condition belonged to the breakpoint"
        );
    }

    #[test]
    fn the_condition_follows_the_breakpoint_that_moves() {
        let (mut buffer, anchor) = buffer_of_three_lines();
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 3);
        breakpoints.remember("file:///main.rs", 3, anchor);
        breakpoints.set_condition("file:///main.rs", 3, Some("count > 3"));

        put_a_line_above(&mut buffer, "zero\n");

        assert!(breakpoints.follow("file:///main.rs", &buffer));
        assert_eq!(breakpoints.lines_of("file:///main.rs"), vec![4]);
        assert_eq!(
            breakpoints.condition_of("file:///main.rs", 4),
            Some("count > 3"),
            "the condition goes where the breakpoint goes"
        );
    }

    #[test]
    fn a_condition_can_be_taken_away() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_condition("file:///main.rs", 7, Some("count > 3"));
        breakpoints.set_condition("file:///main.rs", 7, None);

        assert_eq!(breakpoints.condition_of("file:///main.rs", 7), None);
        assert!(
            breakpoints.lines_of("file:///main.rs") == vec![7],
            "the breakpoint is still there"
        );
    }

    #[test]
    fn a_breakpoint_can_have_a_hit_condition() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_hit_condition("file:///main.rs", 7, Some("3"));

        assert_eq!(
            breakpoints.hit_condition_of("file:///main.rs", 7),
            Some("3"),
            "the third hit is the one that stops the program"
        );
        assert_eq!(breakpoints.hit_conditions_of("file:///main.rs").len(), 1);
    }

    #[test]
    fn the_condition_and_the_hit_condition_do_not_take_each_other_away() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_condition("file:///main.rs", 7, Some("count > 3"));
        breakpoints.set_hit_condition("file:///main.rs", 7, Some("3"));

        // They are two different things: what has to be true, and which
        // time it stops.
        assert_eq!(breakpoints.condition_of("file:///main.rs", 7), Some("count > 3"));
        assert_eq!(breakpoints.hit_condition_of("file:///main.rs", 7), Some("3"));

        // And taking one away does not take the other one.
        breakpoints.set_hit_condition("file:///main.rs", 7, None);
        assert_eq!(
            breakpoints.condition_of("file:///main.rs", 7),
            Some("count > 3")
        );
        assert_eq!(breakpoints.hit_condition_of("file:///main.rs", 7), None);
    }

    #[test]
    fn an_empty_hit_condition_is_no_hit_condition() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_hit_condition("file:///main.rs", 7, Some("  "));

        assert_eq!(breakpoints.hit_condition_of("file:///main.rs", 7), None);
    }

    #[test]
    fn a_breakpoint_that_is_taken_away_takes_its_hit_condition_with_it() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_hit_condition("file:///main.rs", 7, Some("3"));

        assert!(!breakpoints.toggle("file:///main.rs", 7));
        assert_eq!(
            breakpoints.hit_condition_of("file:///main.rs", 7),
            None,
            "the hit condition belonged to the breakpoint"
        );
    }

    #[test]
    fn the_hit_condition_follows_the_breakpoint_that_moves() {
        let (mut buffer, anchor) = buffer_of_three_lines();
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 3);
        breakpoints.remember("file:///main.rs", 3, anchor);
        breakpoints.set_hit_condition("file:///main.rs", 3, Some("3"));

        put_a_line_above(&mut buffer, "zero\n");

        assert!(breakpoints.follow("file:///main.rs", &buffer));
        assert_eq!(breakpoints.lines_of("file:///main.rs"), vec![4]);
        assert_eq!(
            breakpoints.hit_condition_of("file:///main.rs", 4),
            Some("3"),
            "the hit condition goes where the breakpoint goes"
        );
    }

    #[test]
    fn the_hits_of_a_breakpoint_are_counted() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_hit_count("file:///main.rs", 7, 3);

        assert_eq!(breakpoints.hit_count_of("file:///main.rs", 7), Some(3));
        assert_eq!(
            breakpoints.hit_count_of("file:///main.rs", 9),
            None,
            "a breakpoint that was never hit has no count"
        );
    }

    #[test]
    fn the_count_is_forgotten_when_the_breakpoint_moves() {
        let (mut buffer, anchor) = buffer_of_three_lines();
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 3);
        breakpoints.remember("file:///main.rs", 3, anchor);
        breakpoints.set_hit_count("file:///main.rs", 3, 3);

        put_a_line_above(&mut buffer, "zero\n");

        assert!(breakpoints.follow("file:///main.rs", &buffer));
        assert_eq!(
            breakpoints.hit_count_of("file:///main.rs", 4),
            None,
            "a breakpoint at another place is a breakpoint that was not hit yet"
        );
    }

    #[test]
    fn the_counts_are_forgotten_when_a_new_session_starts() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_hit_count("file:///main.rs", 7, 3);

        breakpoints.forget_the_hit_counts();

        assert_eq!(
            breakpoints.hit_count_of("file:///main.rs", 7),
            None,
            "the counts are of the session"
        );
        assert_eq!(
            breakpoints.lines_of("file:///main.rs"),
            vec![7],
            "the breakpoints are still there"
        );
    }

    #[test]
    fn the_breakpoints_that_go_to_the_adapter_carry_the_hit_condition() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);
        breakpoints.set_condition("file:///main.rs", 7, Some("count > 3"));
        breakpoints.set_hit_condition("file:///main.rs", 7, Some("3"));

        let list = breakpoints.with_conditions_of("file:///main.rs");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].line, 7);
        assert_eq!(list[0].condition.as_deref(), Some("count > 3"));
        assert_eq!(
            list[0].hit_condition.as_deref(),
            Some("3"),
            "the adapter is told which hit stops the program"
        );
    }

    #[test]
    fn a_breakpoint_without_a_hit_condition_does_not_mention_one() {
        let mut breakpoints = Breakpoints::default();
        breakpoints.toggle("file:///main.rs", 7);

        let list = breakpoints.with_conditions_of("file:///main.rs");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].hit_condition, None);
        assert_eq!(list[0].condition, None);
    }

    /// The stack of a program that stopped: three frames.
    fn a_stack_of_three_frames() -> Vec<StackFrame> {
        vec![
            StackFrame {
                id: 1,
                name: "main".to_owned(),
                line: Some(12),
                column: Some(1),
                source: Some(codeweaver_dap::protocol::Source {
                    path: Some("file:///work/main.rs".to_owned()),
                    name: None,
                }),
            },
            StackFrame {
                id: 2,
                name: "helper".to_owned(),
                line: Some(8),
                column: Some(1),
                source: Some(codeweaver_dap::protocol::Source {
                    path: Some("file:///work/main.rs".to_owned()),
                    name: None,
                }),
            },
            StackFrame {
                id: 3,
                name: "outer".to_owned(),
                line: Some(3),
                column: Some(1),
                source: Some(codeweaver_dap::protocol::Source {
                    path: Some("file:///work/main.rs".to_owned()),
                    name: None,
                }),
            },
        ]
    }

    /// The window the panel of the debugger is drawn in.
    fn a_window() -> codeweaver_render::Size {
        codeweaver_render::Size {
            width: 1200.0,
            height: 750.0,
        }
    }

    #[test]
    fn a_frame_is_picked_with_its_number_and_its_name() {
        let frames = a_stack_of_three_frames();

        let (id, name) = pick_frame(&frames, 1).expect("the frame is there");
        assert_eq!(id, 2);
        assert_eq!(name, "helper");
    }

    #[test]
    fn a_frame_that_is_not_there_is_not_picked() {
        let frames = a_stack_of_three_frames();
        assert!(pick_frame(&frames, 3).is_none());
        assert!(pick_frame(&frames, 99).is_none());
    }

    #[test]
    fn the_place_of_a_frame_is_its_file_and_its_line() {
        let frames = a_stack_of_three_frames();

        let (path, line) = place_of(&frames[0]).expect("the frame has a place");
        assert_eq!(path, PathBuf::from("/work/main.rs"));
        assert_eq!(line, 12);
    }

    #[test]
    fn a_frame_that_says_a_path_and_not_an_address_has_a_place_too() {
        let frame = StackFrame {
            id: 5,
            name: "main".to_owned(),
            line: Some(3),
            column: None,
            source: Some(codeweaver_dap::protocol::Source {
                path: Some("C:\\work\\main.rs".to_owned()),
                name: None,
            }),
        };

        let (path, line) = place_of(&frame).expect("the frame has a place");
        assert_eq!(path, PathBuf::from("C:\\work\\main.rs"));
        assert_eq!(line, 3);
    }

    #[test]
    fn a_frame_without_a_file_or_a_line_has_no_place() {
        let mut frame = a_stack_of_three_frames()[0].clone();
        assert!(place_of(&frame).is_some());

        frame.source = None;
        assert!(place_of(&frame).is_none(), "no file, no place");

        let mut frame = a_stack_of_three_frames()[0].clone();
        frame.line = None;
        assert!(place_of(&frame).is_none(), "no line, no place");
    }

    #[test]
    fn only_the_answer_of_the_frame_on_the_screen_is_used() {
        // The frame that is on the screen is the one that was picked.
        assert!(the_answer_is_about_this_frame(2, Some(2)));
        // The answer of another frame would say something that is not true.
        assert!(!the_answer_is_about_this_frame(1, Some(2)));
        // Without a frame on the screen no answer is of any use.
        assert!(!the_answer_is_about_this_frame(1, None));
    }

    #[test]
    fn the_pointer_on_a_frame_picks_that_frame() {
        let size = a_window();
        // The panel is at the bottom of the window, and the first frame is
        // on the first row of the column of the stack.
        let top = size.height - crate::layout::STATUS_BAR_HEIGHT - DEBUG_PANEL_HEIGHT + ROW_TOP;

        assert_eq!(frame_at(codeweaver_render::Point { x: 40.0, y: top + 2.0 }, size, 3), Some(0));
        assert_eq!(
            frame_at(codeweaver_render::Point { x: 40.0, y: top + ROW_HEIGHT + 2.0 }, size, 3),
            Some(1)
        );
        assert_eq!(
            frame_at(
                codeweaver_render::Point { x: 40.0, y: top + ROW_HEIGHT * 2.0 + 2.0 },
                size,
                3
            ),
            Some(2)
        );
    }

    #[test]
    fn a_pointer_that_is_not_on_a_frame_picks_nothing() {
        let size = a_window();
        let top = size.height - crate::layout::STATUS_BAR_HEIGHT - DEBUG_PANEL_HEIGHT + ROW_TOP;

        // The column of the variables is not the column of the stack.
        assert_eq!(
            frame_at(
                codeweaver_render::Point { x: VARIABLE_LEFT + 10.0, y: top + 2.0 },
                size,
                3
            ),
            None
        );
        // The text of the document is not the panel.
        assert_eq!(
            frame_at(codeweaver_render::Point { x: 40.0, y: 200.0 }, size, 3),
            None
        );
        // A frame that is not on the screen cannot be picked.
        assert_eq!(
            frame_at(
                codeweaver_render::Point { x: 40.0, y: top + ROW_HEIGHT * 4.0 },
                size,
                3
            ),
            None
        );
    }
}
