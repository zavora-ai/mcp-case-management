//! Integration tests: drive the `CaseStore` (the same entry points the MCP
//! tool methods call) and assert lifecycle, workflow, SLA, audit, and triage.

use mcp_case_management::store::{CaseStore, TriageRule};
use mcp_case_management::types::*;

fn store() -> CaseStore {
    CaseStore::new()
}

#[test]
fn create_get_and_audit() {
    let s = store();
    let c = s.create_case(
        Domain::Banking,
        CaseType::AmlInvestigation,
        "Test AML".into(),
        "structuring suspected".into(),
        Priority::High,
        Severity::Major,
        "acct:1".into(),
        "tester".into(),
        "AML".into(),
    );
    assert!(c.id.starts_with("CASE-"));
    assert_eq!(c.status, CaseStatus::Intake);
    // SLA clocks set from policy.
    assert_eq!(c.sla.policy, "AML-30-day-review");
    let trail = s.get_audit_trail(&c.id).unwrap();
    assert_eq!(trail.len(), 1, "creation should append one audit entry");
    assert_eq!(trail[0].action, "created");
    assert!(s.get_case(&c.id).is_some());
}

#[test]
fn workflow_transitions_enforced() {
    let s = store();
    let c = s.create_case(Domain::Insurance, CaseType::SiuFraud, "t".into(), "staged claim ring".into(), Priority::High, Severity::Major, "policy:9".into(), "siu".into(), "SIU".into());
    // Intake -> Investigating is NOT a legal direct hop.
    assert!(s.transition(&c.id, "a", CaseStatus::Investigating).is_err());
    // Intake -> Triaged -> Investigating is.
    assert!(s.transition(&c.id, "a", CaseStatus::Triaged).is_ok());
    assert!(s.transition(&c.id, "a", CaseStatus::Investigating).is_ok());
    assert!(s.transition(&c.id, "a", CaseStatus::Resolved).is_ok());
    assert!(s.transition(&c.id, "a", CaseStatus::Closed).is_ok());
}

#[test]
fn close_blocked_by_open_tasks() {
    let s = store();
    let c = s.create_case(Domain::Manufacturing, CaseType::EhsIncident, "t".into(), "near miss".into(), Priority::High, Severity::Major, "site:1".into(), "ehs".into(), "EHS".into());
    let t = s.add_task(&c.id, "a", "RCA", None, Some(48)).unwrap();
    // Move to a resolvable state then attempt close with an open task.
    s.transition(&c.id, "a", CaseStatus::Triaged).unwrap();
    s.transition(&c.id, "a", CaseStatus::Investigating).unwrap();
    s.transition(&c.id, "a", CaseStatus::Resolved).unwrap();
    let blocked = s.close_case(&c.id, "a", Disposition::Substantiated, "done");
    assert!(blocked.is_err(), "open task must block closure");
    s.complete_task(&c.id, "a", &t.id).unwrap();
    assert!(s.close_case(&c.id, "a", Disposition::Substantiated, "done").is_ok());
}

#[test]
fn classify_uses_rules() {
    let s = store();
    let (ct, queue, _p, _sev, conf) = s.classify("Adverse event reported: severe reaction after dose");
    assert_eq!(ct, CaseType::PharmacovigilanceCase);
    assert_eq!(queue, "Pharmacovigilance");
    assert!(conf > 0.0);
}

#[test]
fn custom_triage_rule_takes_effect() {
    let s = store();
    s.add_triage_rule(TriageRule {
        keywords: vec!["widget recall".into()],
        case_type: CaseType::General,
        queue: "Recalls".into(),
        priority: Priority::Critical,
        severity: Severity::Critical,
    });
    let (_ct, queue, p, _sev, _c) = s.classify("urgent widget recall needed");
    assert_eq!(queue, "Recalls");
    assert_eq!(p, Priority::Critical);
}

#[test]
fn dedupe_finds_open_similar() {
    let s = store();
    s.create_case(Domain::EnergyUtilities, CaseType::EnergyTheft, "Meter tamper MTR-99".into(), "suspected tampering bypass at meter MTR-99 location".into(), Priority::Medium, Severity::Minor, "meter:MTR-99".into(), "amr".into(), "Revenue Protection".into());
    let dup = s.dedupe_candidate("suspected tampering bypass at meter MTR-99 location reported again");
    assert!(dup.is_some(), "should detect the similar open case");
}

#[test]
fn evidence_and_notes_recorded_in_audit() {
    let s = store();
    let c = s.create_case(Domain::Healthcare, CaseType::PatientComplaint, "t".into(), "patient grievance about care".into(), Priority::Medium, Severity::Minor, "patient:tok-1".into(), "intake".into(), "Patient Relations".into());
    s.add_evidence(&c.id, "a", "statement", "nurse statement", "store://x/1.pdf").unwrap();
    s.add_note(&c.id, NoteVisibility::Internal, "a", "looking into it").unwrap();
    let trail = s.get_audit_trail(&c.id).unwrap();
    assert!(trail.iter().any(|e| e.action == "add_evidence"));
    assert!(trail.iter().any(|e| e.action == "add_note"));
}

#[test]
fn seeded_cases_present() {
    let s = store();
    let all = s.search_cases(None, None, None, None, None, None);
    assert!(all.len() >= 4, "constructor seeds representative cases across domains");
}
