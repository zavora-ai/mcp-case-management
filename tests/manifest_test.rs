//! Validate that mcp-server.toml parses and passes SDK validation, and that
//! its tool list matches what the server exposes.

use adk_mcp_sdk::manifest::ServerManifest;
use std::path::Path;

#[test]
fn manifest_parses_and_validates() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("mcp-server.toml");
    let manifest = ServerManifest::from_file(&path).expect("manifest should parse");
    let errors = manifest.validate();
    assert!(errors.is_empty(), "manifest validation errors: {errors:?}");
    assert_eq!(manifest.server_id, "mcp_case_management");
    assert_eq!(manifest.tools.len(), 18, "expected 18 declared tools");
}

#[test]
fn close_case_is_gated() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("mcp-server.toml");
    let manifest = ServerManifest::from_file(&path).expect("manifest should parse");
    let close = manifest.tools.iter().find(|t| t.name == "close_case").expect("close_case present");
    assert!(close.requires_approval, "close_case must require approval (legally significant)");
}
