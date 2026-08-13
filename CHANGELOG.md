# Changelog

## [1.1.0] - 2026-08-13

### Changed
- Upgraded to rmcp 3.1.2 and raised the minimum supported Rust version to 1.94.1.
- Added MCP 2026-07-28 stateless request handling while retaining MCP 2025-11-25 initialization compatibility.

### Added
- Per-request identity and protocol metadata, on-demand discovery/cache hints, and the configured Tasks and sealed MRTR approval policies.

## [1.0.0] - 2026-06-07

### Added
- 18 MCP tools: 8 case-lifecycle + 5 evidence/tasks/parties + 2 triage-config + 3 agentic
- Generic `Case` model spanning regulated-industry agents: AML, fraud dispute, energy theft,
  patient complaint, regulatory complaint, SIU fraud, EHS incident, GxP deviation, pharmacovigilance
- Unified lifecycle workflow with enforced transitions:
  intake → triaged → investigating → pending_info/escalated → resolved → closed
- `intake_case` — end-to-end classify → deduplicate → create/link with SLA clocks and decision trace
- `triage_case` — re-classify, SLA breach check, related-case detection, action recommendations (advisory)
- `investigate_case` — domain-specific task-checklist generation, attached and advanced to investigating
- Immutable audit trail (chain of custody) appended on every mutation
- Evidence-by-reference (content-store URIs) and opaque subject/entity tokens — no raw PII
- Per-`case_type` SLA/regulatory clocks with acknowledge/resolve breach detection
- Configurable keyword triage rules with confidence-scored classification
- Gated `close_case` (requires approval in production; blocked while tasks remain open)
- `HealthCheck` trait implementation for registry monitoring
- `mcp-server.toml` manifest for ADK registry onboarding
- Structured tracing with `tracing-subscriber` (env-filter)
- 10 integration tests covering lifecycle, transition enforcement, SLA, audit, triage, dedupe, and manifest validation
