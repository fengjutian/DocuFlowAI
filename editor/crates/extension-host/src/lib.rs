//! The extension host: the protocol the editor and a host speak, and the
//! process the editor starts.
//!
//! The editor does not run extension code itself. It starts a **host** — a
//! program of its own — and talks to it in JSON-RPC, one message per line:
//!
//! ```text
//! {"jsonrpc":"2.0","id":1,"method":"initialize","params":{...}}
//! {"jsonrpc":"2.0","id":1,"result":{"ok":true}}
//! {"jsonrpc":"2.0","method":"log","params":{"level":"info","message":"..."}}
//! ```
//!
//! This crate is the conversation and nothing else: it does not know what an
//! extension is (that is `codeweaver-extensions`), and it does not know what
//! a window is. The checks use the fake host next to it
//! (`fake-extension-host`), the way the checks of the debugger use a fake
//! debug adapter: the protocol is what is being checked, not a particular
//! language a host happens to be written in.

mod client;
pub mod fake;
pub mod protocol;
mod session;

pub use client::{Client, HostError};
pub use protocol::{Message, Notification, Request, Response, RpcError};
pub use session::{HostEvent, HostSession, LoadedExtension, Subject};
