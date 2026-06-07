//! Case Management MCP Server library surface.
//!
//! Exposes the domain types, in-memory store, and MCP server so integration
//! tests can drive the same entry points the JSON-RPC layer dispatches to.

pub mod server;
pub mod store;
pub mod types;
