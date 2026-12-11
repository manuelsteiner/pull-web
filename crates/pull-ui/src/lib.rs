//! The web pages. Topcoat renders them; every read and write goes through
//! `pull-service`. Authorization is checked in each handler (`guard`), not in
//! a layout, because shard and route requests skip layouts.

pub mod app;
pub mod dates;
mod session_store;
pub mod ui;

pub use app::router;
