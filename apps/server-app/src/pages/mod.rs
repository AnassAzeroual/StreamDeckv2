//! Server control center pages. Each module adds an inherent impl on
//! [`crate::app::ServerApp`] for one sidebar page.

pub(crate) mod access;
pub(crate) mod clients;
pub(crate) mod compatibility;
pub(crate) mod logs;
pub(crate) mod overview;
pub(crate) mod settings;
