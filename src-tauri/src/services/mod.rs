//! Application services orchestrating `mangacore`, SQLite repositories, caching, and notifications.

pub(crate) mod app_release;
pub(crate) mod background;
pub(crate) mod backup_service;
pub(crate) mod comics;
pub(crate) mod extension_runtime;
pub(crate) mod extensions;
pub(crate) mod layout_detect;
pub(crate) mod library;
pub(crate) mod reader;
pub(crate) mod rtmaga_codec;
pub(crate) mod sources;
pub(crate) mod sync;
pub(crate) mod updater;
pub(crate) mod url_manga;
