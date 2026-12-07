//! A `/review` turn that fails still gives the session its mode back: the guard
//! is released on the line's own path, not only in the guard's own tests.
#![cfg(all(test, unix))]
