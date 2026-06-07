use chrono::{DateTime, Utc};
use rmcp::schemars;
use serde::{Deserialize, Serialize};

/// Regulated industry domain a case belongs to. Drives default workflows,
/// SLA/regulatory clocks, and the kind of agent operating on the case.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Banking,
    EnergyUtilities,
    Healthcare,
    Insurance,
    Manufacturing,
    Pharmaceuticals,
    RetailEcommerce,
}

/// The kind of case. Spans the investigation/complaint/incident families used
/// by the domain agents (AML, fraud dispute, energy theft, patient complaint,
/// regulatory complaint, SIU fraud, EHS incident, GxP deviation, PV case, etc.).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaseType {
    /// Banking — AML transaction monitoring alert/investigation.
    AmlInvestigation,
    /// Banking / retail — fraud dispute or chargeback.
    FraudDispute,
    /// Energy & utilities — suspected energy theft / meter tampering.
    EnergyTheft,
    /// Healthcare — patient complaint / grievance.
    PatientComplaint,
    /// Insurance — regulatory complaint (e.g., DOI escalation).
    RegulatoryComplaint,
    /// Insurance — Special Investigations Unit (SIU) fraud referral.
    SiuFraud,
    /// Manufacturing — Environment, Health & Safety incident.
    EhsIncident,
    /// Pharmaceuticals — GxP deviation investigation.
    GxpDeviation,
    /// Pharmaceuticals — pharmacovigilance / adverse event case.
    PharmacovigilanceCase,
    /// Generic case when none of the above fit.
    General,
}

/// Lifecycle state. A single workflow that fits investigation/complaint/incident
/// processes: intake → triage → investigation → (escalation) → resolution → closure.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaseStatus {
    /// Newly created, not yet triaged.
    Intake,
    /// Triaged and prioritized, awaiting/under investigation.
    Triaged,
    /// Active investigation underway.
    Investigating,
    /// Waiting on a third party (customer, regulator, lab, vendor).
    PendingInfo,
    /// Escalated to a specialist team or higher authority.
    Escalated,
    /// Work complete, pending final review/QA.
    Resolved,
    /// Closed with a disposition.
    Closed,
}

/// Case priority.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Critical,
    High,
    Medium,
    Low,
}

/// Severity — distinct from priority; reflects regulatory/safety impact
/// (e.g., GxP critical deviation, EHS lost-time injury, PV serious AE).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Critical,
    Major,
    Minor,
    Informational,
}

/// Final disposition recorded at closure.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    /// Allegation/alert confirmed (fraud found, theft confirmed, deviation real).
    Substantiated,
    /// Investigated and not confirmed.
    Unsubstantiated,
    /// Resolved in the subject's/customer's favor.
    ResolvedFavorable,
    /// Resolved against the subject/customer.
    ResolvedUnfavorable,
    /// Referred onward (SAR filed, regulator notified, law enforcement).
    Referred,
    /// Duplicate of another case.
    Duplicate,
    /// No action required.
    NoActionRequired,
}

/// Visibility of a note — internal working notes vs. records shareable with
/// the subject/regulator.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NoteVisibility {
    Internal,
    External,
}

/// A linked party or object on the case (customer, account, meter, device,
/// product batch, claim, transaction, patient — referenced by id, never PII).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LinkedEntity {
    /// Entity kind, e.g. "account", "transaction", "meter", "claim", "batch",
    /// "device", "patient_ref", "policy".
    pub entity_type: String,
    /// Opaque identifier/reference (no raw PII — use tokens/refs).
    pub entity_ref: String,
    /// Optional human-readable label.
    pub label: Option<String>,
}

/// An evidence/attachment record. Stores a reference, not the bytes — the
/// document/artifact lives in a content store.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Evidence {
    pub id: String,
    /// e.g. "transaction_log", "screenshot", "lab_result", "statement",
    /// "photo", "meter_reading", "chargeback_doc".
    pub kind: String,
    pub description: String,
    /// Reference/URI to the artifact in the content store.
    pub uri: String,
    pub added_by: String,
    pub added_at: DateTime<Utc>,
}

/// A note / case journal entry.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Note {
    pub id: String,
    pub visibility: NoteVisibility,
    pub author: String,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

/// An investigation task / checklist item on the case.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Task {
    pub id: String,
    pub description: String,
    pub assignee: Option<String>,
    pub done: bool,
    pub due_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Immutable audit-trail entry. Every mutation appends one — investigations
/// require a defensible chain of custody.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AuditEntry {
    pub at: DateTime<Utc>,
    pub actor: String,
    pub action: String,
    pub detail: String,
}

/// SLA / regulatory clock. Many domains have statutory deadlines (e.g., AML SAR
/// filing windows, DOI complaint response, PV expedited reporting).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CaseSla {
    /// Named policy/regulation, e.g. "DOI-15-day", "PV-15-day-expedited".
    pub policy: String,
    pub acknowledge_due: DateTime<Utc>,
    pub resolve_due: DateTime<Utc>,
    pub acknowledge_breached: bool,
    pub resolve_breached: bool,
}

/// A case — the central record.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Case {
    pub id: String,
    pub domain: Domain,
    pub case_type: CaseType,
    pub title: String,
    pub description: String,
    pub status: CaseStatus,
    pub priority: Priority,
    pub severity: Severity,
    /// The party the case is about (opaque reference/token, not raw PII).
    pub subject_ref: String,
    pub assignee: Option<String>,
    pub queue: String,
    pub reporter: String,
    pub linked_entities: Vec<LinkedEntity>,
    pub evidence: Vec<Evidence>,
    pub notes: Vec<Note>,
    pub tasks: Vec<Task>,
    pub audit_trail: Vec<AuditEntry>,
    pub sla: CaseSla,
    pub tags: Vec<String>,
    pub disposition: Option<Disposition>,
    pub resolution_summary: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
}
