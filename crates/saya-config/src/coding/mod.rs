mod check;
mod extensions;
pub use check::{CheckFile, ResolvedCheck};
pub use extensions::{ExtensionProfile, ExtensionProtocol, ExtensionToolEffect};
mod merge;
mod resolve;

pub(crate) use merge::merge;
pub use resolve::ResolvedCoding;
pub(crate) use resolve::resolve;
