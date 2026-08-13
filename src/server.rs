use crate::store::{CaseStore, TriageRule};
use crate::types::*;
use adk_mcp_sdk::{HealthCheck, HealthStatus};
use rmcp::{handler::server::wrapper::Parameters, schemars, tool, tool_router};
use serde::Deserialize;
use std::sync::Arc;

// ── tool inputs ──────────────────────────────────────────────────────────

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateCaseInput {
    pub domain: Domain,
    pub case_type: CaseType,
    pub title: String,
    pub description: String,
    #[serde(default = "default_priority")]
    pub priority: Priority,
    #[serde(default = "default_severity")]
    pub severity: Severity,
    /// Opaque reference/token for the subject (no raw PII).
    pub subject_ref: String,
    pub reporter: String,
    #[serde(default = "default_queue")]
    pub queue: String,
}
fn default_priority() -> Priority { Priority::Medium }
fn default_severity() -> Severity { Severity::Minor }
fn default_queue() -> String { "General Intake".into() }

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetCaseInput { pub id: String }

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SearchCasesInput {
    pub query: Option<String>,
    pub domain: Option<Domain>,
    pub case_type: Option<CaseType>,
    pub status: Option<CaseStatus>,
    pub assignee: Option<String>,
    pub queue: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpdateCaseInput {
    pub id: String,
    pub actor: String,
    pub priority: Option<Priority>,
    pub severity: Option<Severity>,
    pub queue: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TransitionInput { pub id: String, pub actor: String, pub status: CaseStatus }

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AssignInput { pub id: String, pub actor: String, pub assignee: String }

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AddNoteInput {
    pub id: String,
    pub author: String,
    pub body: String,
    #[serde(default = "default_internal")]
    pub visibility: NoteVisibility,
}
fn default_internal() -> NoteVisibility { NoteVisibility::Internal }

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AddEvidenceInput {
    pub id: String,
    pub actor: String,
    /// e.g. "transaction_log", "lab_result", "photo", "meter_reading".
    pub kind: String,
    pub description: String,
    /// Reference/URI to the artifact in the content store.
    pub uri: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AddTaskInput {
    pub id: String,
    pub actor: String,
    pub description: String,
    pub assignee: Option<String>,
    pub due_hours: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CompleteTaskInput { pub id: String, pub actor: String, pub task_id: String }

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LinkEntityInput {
    pub id: String,
    pub actor: String,
    pub entity_type: String,
    pub entity_ref: String,
    pub label: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CloseCaseInput {
    pub id: String,
    pub actor: String,
    pub disposition: Disposition,
    pub summary: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AuditTrailInput { pub id: String }

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AddTriageRuleInput {
    pub keywords: Vec<String>,
    pub case_type: CaseType,
    pub queue: String,
    pub priority: Priority,
    pub severity: Severity,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ClassifyInput { pub text: String }

// agentic
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct IntakeCaseInput {
    /// Free-text report/alert describing the issue.
    pub report: String,
    pub domain: Domain,
    pub reporter: String,
    /// Opaque subject reference/token (no raw PII).
    pub subject_ref: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CaseIdActorInput { pub id: String, pub actor: String }

// ── server ────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct CaseServer {
    pub store: Arc<CaseStore>,
}

#[tool_router]
impl CaseServer {
    #[tool(description = "Create a case (investigation, complaint, dispute, deviation, or incident). Returns the new case id, status, SLA policy, and clocks.")]
    fn create_case(&self, Parameters(i): Parameters<CreateCaseInput>) -> String {
        let c = self.store.create_case(i.domain, i.case_type, i.title, i.description, i.priority, i.severity, i.subject_ref, i.reporter, i.queue);
        serde_json::to_string_pretty(&serde_json::json!({
            "id": c.id, "domain": c.domain, "case_type": c.case_type, "status": c.status,
            "priority": c.priority, "severity": c.severity, "queue": c.queue,
            "sla": c.sla,
        })).unwrap()
    }

    #[tool(description = "Get full case details: status, parties, evidence, notes, tasks, SLA, audit trail, disposition.")]
    fn get_case(&self, Parameters(i): Parameters<GetCaseInput>) -> String {
        match self.store.get_case(&i.id) {
            Some(c) => serde_json::to_string_pretty(&c).unwrap(),
            None => format!("Case not found: {}", i.id),
        }
    }

    #[tool(description = "Search/filter cases by free text, domain, case_type, status, assignee, or queue. Returns ranked summaries.")]
    fn search_cases(&self, Parameters(i): Parameters<SearchCasesInput>) -> String {
        let results = self.store.search_cases(i.query.as_deref(), i.domain, i.case_type, i.status, i.assignee.as_deref(), i.queue.as_deref());
        let summary: Vec<serde_json::Value> = results.iter().map(|c| serde_json::json!({
            "id": c.id, "title": c.title, "domain": c.domain, "case_type": c.case_type,
            "status": c.status, "priority": c.priority, "severity": c.severity,
            "assignee": c.assignee, "queue": c.queue,
        })).collect();
        serde_json::to_string_pretty(&serde_json::json!({"count": summary.len(), "cases": summary})).unwrap()
    }

    #[tool(description = "Update case priority, severity, queue, or tags. Appends to the audit trail.")]
    fn update_case(&self, Parameters(i): Parameters<UpdateCaseInput>) -> String {
        match self.store.update_fields(&i.id, &i.actor, i.priority, i.severity, i.queue, i.tags) {
            Ok(c) => serde_json::to_string_pretty(&serde_json::json!({"id": c.id, "priority": c.priority, "severity": c.severity, "queue": c.queue, "tags": c.tags, "updated": true})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Move a case through the workflow (intake → triaged → investigating → pending_info/escalated → resolved → closed). Enforces valid transitions.")]
    fn transition_case(&self, Parameters(i): Parameters<TransitionInput>) -> String {
        match self.store.transition(&i.id, &i.actor, i.status) {
            Ok(c) => serde_json::to_string_pretty(&serde_json::json!({"id": c.id, "status": c.status, "updated_at": c.updated_at})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Assign a case to an investigator/handler.")]
    fn assign_case(&self, Parameters(i): Parameters<AssignInput>) -> String {
        match self.store.assign(&i.id, &i.actor, &i.assignee) {
            Ok(c) => serde_json::to_string_pretty(&serde_json::json!({"id": c.id, "assignee": c.assignee})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Add an internal or external note to the case journal.")]
    fn add_note(&self, Parameters(i): Parameters<AddNoteInput>) -> String {
        match self.store.add_note(&i.id, i.visibility, &i.author, &i.body) {
            Ok(n) => serde_json::to_string_pretty(&serde_json::json!({"note_id": n.id, "visibility": n.visibility, "added": true})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Attach an evidence/artifact reference (stored by URI in the content store, never raw bytes/PII). Recorded in the chain of custody.")]
    fn add_evidence(&self, Parameters(i): Parameters<AddEvidenceInput>) -> String {
        match self.store.add_evidence(&i.id, &i.actor, &i.kind, &i.description, &i.uri) {
            Ok(ev) => serde_json::to_string_pretty(&serde_json::json!({"evidence_id": ev.id, "kind": ev.kind, "uri": ev.uri, "added": true})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Add an investigation task / checklist item, optionally assigned with a due window (hours).")]
    fn add_task(&self, Parameters(i): Parameters<AddTaskInput>) -> String {
        match self.store.add_task(&i.id, &i.actor, &i.description, i.assignee, i.due_hours) {
            Ok(t) => serde_json::to_string_pretty(&serde_json::json!({"task_id": t.id, "due_at": t.due_at, "added": true})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Mark an investigation task complete.")]
    fn complete_task(&self, Parameters(i): Parameters<CompleteTaskInput>) -> String {
        match self.store.complete_task(&i.id, &i.actor, &i.task_id) {
            Ok(t) => serde_json::to_string_pretty(&serde_json::json!({"task_id": t.id, "done": t.done, "completed_at": t.completed_at})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Link a related entity (account, transaction, meter, claim, batch, device, policy) to the case by opaque reference.")]
    fn link_entity(&self, Parameters(i): Parameters<LinkEntityInput>) -> String {
        match self.store.link_entity(&i.id, &i.actor, &i.entity_type, &i.entity_ref, i.label) {
            Ok(c) => serde_json::to_string_pretty(&serde_json::json!({"id": c.id, "linked_entities": c.linked_entities, "linked": true})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Close a case with a disposition and resolution summary. Blocked if open tasks remain. Gated: requires approval in production.")]
    fn close_case(&self, Parameters(i): Parameters<CloseCaseInput>) -> String {
        match self.store.close_case(&i.id, &i.actor, i.disposition, &i.summary) {
            Ok(c) => serde_json::to_string_pretty(&serde_json::json!({"id": c.id, "status": c.status, "disposition": c.disposition, "closed_at": c.closed_at})).unwrap(),
            Err(e) => format!("Error: {e}"),
        }
    }

    #[tool(description = "Get the immutable audit trail (chain of custody) for a case.")]
    fn get_audit_trail(&self, Parameters(i): Parameters<AuditTrailInput>) -> String {
        match self.store.get_audit_trail(&i.id) {
            Some(trail) => serde_json::to_string_pretty(&serde_json::json!({"id": i.id, "entries": trail.len(), "audit_trail": trail})).unwrap(),
            None => format!("Case not found: {}", i.id),
        }
    }

    #[tool(description = "Add a triage rule mapping keywords to case_type/queue/priority/severity. Tunes auto-classification per domain without code changes.")]
    fn add_triage_rule(&self, Parameters(i): Parameters<AddTriageRuleInput>) -> String {
        self.store.add_triage_rule(TriageRule { keywords: i.keywords.clone(), case_type: i.case_type, queue: i.queue.clone(), priority: i.priority, severity: i.severity });
        serde_json::to_string_pretty(&serde_json::json!({"added": true, "keywords": i.keywords, "case_type": i.case_type, "queue": i.queue})).unwrap()
    }

    #[tool(description = "Classify free text into a case_type/queue/priority/severity with a confidence score, using configured triage rules. Advisory — creates nothing.")]
    fn classify_text(&self, Parameters(i): Parameters<ClassifyInput>) -> String {
        let (case_type, queue, priority, severity, confidence) = self.store.classify(&i.text);
        serde_json::to_string_pretty(&serde_json::json!({
            "case_type": case_type, "queue": queue, "priority": priority, "severity": severity, "confidence": confidence,
        })).unwrap()
    }

    // ═══════════════════════════════════════════════════════════════════
    // AGENTIC TOOLS — compose the primitives into end-to-end workflows
    // ═══════════════════════════════════════════════════════════════════

    #[tool(description = "Intake a free-text report end-to-end: classify → deduplicate against open cases → create case (or link to existing) with SLA clocks. Returns the outcome and a decision trace.")]
    fn intake_case(&self, Parameters(i): Parameters<IntakeCaseInput>) -> String {
        let mut trace = Vec::new();

        // 1) classify
        let (case_type, queue, priority, severity, confidence) = self.store.classify(&i.report);
        trace.push(serde_json::json!({"step": "classify", "case_type": case_type, "queue": queue, "priority": priority, "severity": severity, "confidence": confidence}));

        // 2) deduplicate
        if let Some(dup) = self.store.dedupe_candidate(&i.report) {
            let _ = self.store.add_note(&dup.id, NoteVisibility::Internal, "case-agent", &format!("Possible duplicate report from {}: {}", i.reporter, i.report));
            trace.push(serde_json::json!({"step": "deduplicate", "found": dup.id}));
            return serde_json::to_string_pretty(&serde_json::json!({
                "outcome": "linked_to_existing",
                "existing_case": dup.id,
                "message": format!("A related open case {} already exists; the report was attached.", dup.id),
                "trace": trace,
            })).unwrap();
        }
        trace.push(serde_json::json!({"step": "deduplicate", "result": "no_duplicate"}));

        // 3) create
        let title = i.report.chars().take(80).collect::<String>();
        let case = self.store.create_case(i.domain, case_type, title, i.report.clone(), priority, severity, i.subject_ref, i.reporter, queue.clone());
        trace.push(serde_json::json!({"step": "create_case", "id": case.id}));

        serde_json::to_string_pretty(&serde_json::json!({
            "outcome": "case_created",
            "case_id": case.id,
            "case_type": case_type,
            "priority": priority,
            "severity": severity,
            "queue": queue,
            "classification_confidence": confidence,
            "sla": case.sla,
            "trace": trace,
        })).unwrap()
    }

    #[tool(description = "Triage an existing case: re-classify from its text, check SLA breach risk, find related open cases, and recommend priority/queue actions. Advisory — does not mutate the case.")]
    fn triage_case(&self, Parameters(i): Parameters<CaseIdActorInput>) -> String {
        let case = match self.store.get_case(&i.id) {
            Some(c) => c,
            None => return format!("Case not found: {}", i.id),
        };
        let text = format!("{} {}", case.title, case.description);
        let (s_type, s_queue, s_priority, s_severity, confidence) = self.store.classify(&text);
        let related = self.store.search_cases(None, Some(case.domain), Some(case.case_type), Some(CaseStatus::Investigating), None, None);
        let related_count = related.iter().filter(|c| c.id != case.id).count();

        serde_json::to_string_pretty(&serde_json::json!({
            "case_id": case.id,
            "current": {"priority": case.priority, "severity": case.severity, "queue": case.queue, "status": case.status},
            "suggested": {"case_type": s_type, "priority": s_priority, "severity": s_severity, "queue": s_queue, "confidence": confidence},
            "sla": case.sla,
            "related_open_cases": related_count,
            "recommendations": {
                "reprioritize": format!("{:?}", s_priority) != format!("{:?}", case.priority),
                "reroute": s_queue != case.queue,
                "escalate": case.sla.resolve_breached || matches!(s_severity, Severity::Critical),
            },
        })).unwrap()
    }

    #[tool(description = "Build an investigation plan for a case: generate a domain-appropriate task checklist, attach it to the case, and advance it to investigating. Returns the created tasks and trace.")]
    fn investigate_case(&self, Parameters(i): Parameters<CaseIdActorInput>) -> String {
        let case = match self.store.get_case(&i.id) {
            Some(c) => c,
            None => return format!("Case not found: {}", i.id),
        };
        let steps = investigation_plan(case.case_type);
        let mut created = Vec::new();
        for (desc, due_h) in &steps {
            if let Ok(t) = self.store.add_task(&case.id, &i.actor, desc, None, Some(*due_h)) {
                created.push(serde_json::json!({"task_id": t.id, "description": t.description, "due_at": t.due_at}));
            }
        }
        // Advance workflow toward investigating where valid.
        if matches!(case.status, CaseStatus::Intake) {
            let _ = self.store.transition(&case.id, &i.actor, CaseStatus::Triaged);
        }
        let _ = self.store.transition(&case.id, &i.actor, CaseStatus::Investigating);
        let after = self.store.get_case(&case.id).map(|c| c.status);

        serde_json::to_string_pretty(&serde_json::json!({
            "case_id": case.id,
            "case_type": case.case_type,
            "status": after,
            "tasks_created": created.len(),
            "tasks": created,
        })).unwrap()
    }
}

/// Domain-appropriate investigation checklists: (task description, due hours).
fn investigation_plan(case_type: CaseType) -> Vec<(&'static str, i64)> {
    match case_type {
        CaseType::AmlInvestigation => vec![
            ("Pull 90-day transaction history for the subject account", 24),
            ("Review KYC/CDD profile and expected activity", 48),
            ("Assess structuring/layering indicators", 72),
            ("Decide SAR filing recommendation", 120),
        ],
        CaseType::FraudDispute => vec![
            ("Gather transaction and device/auth evidence", 24),
            ("Issue provisional credit if Reg E applies", 24),
            ("Contact merchant / request chargeback docs", 72),
            ("Make final liability determination", 168),
        ],
        CaseType::EnergyTheft => vec![
            ("Pull interval meter data and tamper flags", 24),
            ("Schedule field inspection of the meter", 48),
            ("Quantify unbilled usage / back-bill estimate", 72),
        ],
        CaseType::PatientComplaint => vec![
            ("Acknowledge complaint to patient/representative", 48),
            ("Gather care-team statements and records refs", 120),
            ("Draft grievance response", 168),
        ],
        CaseType::RegulatoryComplaint => vec![
            ("Acknowledge receipt to the regulator", 24),
            ("Assemble claim/policy timeline and evidence", 120),
            ("Draft formal regulator response", 240),
        ],
        CaseType::SiuFraud => vec![
            ("Score referral indicators and red flags", 48),
            ("Collect supporting evidence and statements", 240),
            ("Decide accept/decline SIU investigation", 336),
        ],
        CaseType::EhsIncident => vec![
            ("Secure the scene and gather initial facts", 8),
            ("Classify recordability (OSHA) and severity", 48),
            ("Run root-cause analysis (5-Why / fishbone)", 120),
            ("Define corrective/preventive actions", 168),
        ],
        CaseType::GxpDeviation => vec![
            ("Contain affected batch/material", 24),
            ("Perform root-cause investigation", 168),
            ("Assess product/patient impact", 240),
            ("Open CAPA and QA disposition", 480),
        ],
        CaseType::PharmacovigilanceCase => vec![
            ("Assess seriousness and expectedness", 24),
            ("Determine causality and reporting class", 72),
            ("Prepare expedited report if required", 240),
        ],
        CaseType::General => vec![
            ("Gather initial facts and evidence", 24),
            ("Investigate and document findings", 72),
        ],
    }
}

#[async_trait::async_trait]
impl HealthCheck for CaseServer {
    async fn check_health(&self) -> HealthStatus {
        HealthStatus { healthy: true, message: Some("operational".into()), latency_ms: Some(1) }
    }
}

adk_mcp_sdk::mcp_2026_server! {
    server: CaseServer,
    task_tools: ["add_task", "complete_task"],
    approval_tools: ["close_case"],
    cache_ttl_ms: 60_000,
}
