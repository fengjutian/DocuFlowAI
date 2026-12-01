//! A host for the checks: it speaks the protocol and does nothing else.
//!
//! The editor's checks must not depend on Node being installed, nor on a real
//! extension: this program is a host the way a fake adapter is a debug
//! adapter — the protocol is what is being checked.
//!
//! The host itself lives in the library next to it (`fake`), so that the
//! checks of the editor can start it as well.

fn main() {
    codeweaver_extension_host::fake::run();
}
