//! What the Porchside apps have in common. Each app draws its own screens and
//! makes its own connections, and everything between those two is here once.

mod address;
mod api;
mod art;
mod format;
mod http;
mod movies;
mod playing;
mod screen;
mod terminal;
mod texts;
mod touch;

pub use address::*;
pub use api::*;
pub use art::*;
pub use format::*;
pub use http::*;
pub use movies::*;
pub use playing::*;
pub use screen::*;
pub use terminal::*;
pub use texts::*;
pub use touch::*;

uniffi::setup_scaffolding!();
