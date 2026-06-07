use crate::types::*;
use chrono::{Duration, Utc};
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

/// Configurable triage rule: keyword(s) → case_type/queue/priority/severity.
/// Lets each domain tune auto-classification without code changes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TriageRule {
    pub keywords: Vec<String>,
    pub case_type: CaseType,
    pub queue: String,
    pub priority: Priority,
    pub severity: Severity,
}

/// Per-(domain,type) SLA policy in hours.
#[derive(Debug, Clone)]
struct SlaPolicy {
    name: &'static str,
    acknowledge_hours: i64,
    resolve_hours: i64,
}

pub struct CaseStore {
    cases: Mutex<HashMap<String, Case>>,
    triage_rules: Mutex<Vec<TriageRule>>,
    next_seq: Mutex<u64>,
}

impl Default for CaseStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CaseStore {
    pub fn new() -> Self {
        let store = Self {
            cases: Mutex::new(HashMap::new()),
            triage_rules: Mutex::new(default_triage_rules()),
            next_seq: Mutex::new(1000),
        };
        store.seed();
        store
    }

    // ── id + sla helpers ────────────────────────────────────────────────

    fn next_id(&self) -> String {
        let mut n = self.next_seq.lock().unwrap();
        *n += 1;
        format!("CASE-{}", *n)
    }

    fn sla_for(case_type: CaseType) -> SlaPolicy {
        // Representative statutory/operational clocks. Tunable per deployment.
        match case_type {
            CaseType::AmlInvestigation => SlaPolicy { name: "AML-30-day-review", acknowledge_hours: 24, resolve_hours: 720 },
            CaseType::FraudDispute => SlaPolicy { name: "RegE-10-day-provisional", acknowledge_hours: 24, resolve_hours: 240 },
            CaseType::EnergyTheft => SlaPolicy { name: "Utility-theft-field-72h", acknowledge_hours: 24, resolve_hours: 72 },
            CaseType::PatientComplaint => SlaPolicy { name: "Grievance-7-day-ack", acknowledge_hours: 168, resolve_hours: 720 },
            CaseType::RegulatoryComplaint => SlaPolicy { name: "DOI-15-day-response", acknowledge_hours: 72, resolve_hours: 360 },
            CaseType::SiuFraud => SlaPolicy { name: "SIU-referral-review", acknowledge_hours: 48, resolve_hours: 1440 },
            CaseType::EhsIncident => SlaPolicy { name: "OSHA-incident-review", acknowledge_hours: 8, resolve_hours: 192 },
            CaseType::GxpDeviation => SlaPolicy { name: "GxP-deviation-30-day", acknowledge_hours: 24, resolve_hours: 720 },
            CaseType::PharmacovigilanceCase => SlaPolicy { name: "PV-15-day-expedited", acknowledge_hours: 24, resolve_hours: 360 },
            CaseType::General => SlaPolicy { name: "Standard-5-day", acknowledge_hours: 24, resolve_hours: 120 },
        }
    }

    fn build_sla(case_type: CaseType) -> CaseSla {
        let p = Self::sla_for(case_type);
        let now = Utc::now();
        CaseSla {
            policy: p.name.to_string(),
            acknowledge_due: now + Duration::hours(p.acknowledge_hours),
            resolve_due: now + Duration::hours(p.resolve_hours),
            acknowledge_breached: false,
            resolve_breached: false,
        }
    }

    fn refresh_sla(case: &mut Case) {
        let now = Utc::now();
        let acknowledged = !matches!(case.status, CaseStatus::Intake);
        let resolved = matches!(case.status, CaseStatus::Resolved | CaseStatus::Closed);
        if !acknowledged {
            case.sla.acknowledge_breached = now > case.sla.acknowledge_due;
        }
        if !resolved {
            case.sla.resolve_breached = now > case.sla.resolve_due;
        }
    }

    fn audit(case: &mut Case, actor: &str, action: &str, detail: impl Into<String>) {
        case.audit_trail.push(AuditEntry {
            at: Utc::now(),
            actor: actor.to_string(),
            action: action.to_string(),
            detail: detail.into(),
        });
        case.updated_at = Utc::now();
    }

    // ── case CRUD ────────────────────────────────────────────────────────

    #[allow(clippy::too_many_arguments)]
    pub fn create_case(
        &self,
        domain: Domain,
        case_type: CaseType,
        title: String,
        description: String,
        priority: Priority,
        severity: Severity,
        subject_ref: String,
        reporter: String,
        queue: String,
    ) -> Case {
        let id = self.next_id();
        let now = Utc::now();
        let mut case = Case {
            id: id.clone(),
            domain,
            case_type,
            title,
            description,
            status: CaseStatus::Intake,
            priority,
            severity,
            subject_ref,
            assignee: None,
            queue,
            reporter: reporter.clone(),
            linked_entities: Vec::new(),
            evidence: Vec::new(),
            notes: Vec::new(),
            tasks: Vec::new(),
            audit_trail: Vec::new(),
            sla: Self::build_sla(case_type),
            tags: Vec::new(),
            disposition: None,
            resolution_summary: None,
            created_at: now,
            updated_at: now,
            closed_at: None,
        };
        Self::audit(&mut case, &reporter, "created", format!("case opened ({:?})", case_type));
        self.cases.lock().unwrap().insert(id.clone(), case.clone());
        case
    }

    pub fn get_case(&self, id: &str) -> Option<Case> {
        let mut cases = self.cases.lock().unwrap();
        if let Some(c) = cases.get_mut(id) {
            Self::refresh_sla(c);
            return Some(c.clone());
        }
        None
    }

    /// Search/filter cases. All filters are ANDed; `query` matches title/description.
    pub fn search_cases(
        &self,
        query: Option<&str>,
        domain: Option<Domain>,
        case_type: Option<CaseType>,
        status: Option<CaseStatus>,
        assignee: Option<&str>,
        queue: Option<&str>,
    ) -> Vec<Case> {
        let q = query.map(|s| s.to_lowercase());
        let mut out: Vec<Case> = self
            .cases
            .lock()
            .unwrap()
            .values()
            .filter(|c| {
                q.as_ref().is_none_or(|qq| {
                    c.title.to_lowercase().contains(qq) || c.description.to_lowercase().contains(qq)
                }) && domain.is_none_or(|d| c.domain == d)
                    && case_type.is_none_or(|t| c.case_type == t)
                    && status.is_none_or(|s| c.status == s)
                    && assignee.is_none_or(|a| c.assignee.as_deref() == Some(a))
                    && queue.is_none_or(|qn| c.queue.eq_ignore_ascii_case(qn))
            })
            .cloned()
            .collect();
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out
    }

    pub fn update_fields(
        &self,
        id: &str,
        actor: &str,
        priority: Option<Priority>,
        severity: Option<Severity>,
        queue: Option<String>,
        tags: Option<Vec<String>>,
    ) -> Result<Case, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        if let Some(p) = priority { c.priority = p; Self::audit(c, actor, "update_priority", format!("{p:?}")); }
        if let Some(s) = severity { c.severity = s; Self::audit(c, actor, "update_severity", format!("{s:?}")); }
        if let Some(qn) = queue { c.queue = qn.clone(); Self::audit(c, actor, "update_queue", qn); }
        if let Some(t) = tags { c.tags = t.clone(); Self::audit(c, actor, "update_tags", t.join(",")); }
        Ok(c.clone())
    }

    /// Valid transitions for the case workflow.
    fn can_transition(from: CaseStatus, to: CaseStatus) -> bool {
        use CaseStatus::*;
        matches!(
            (from, to),
            (Intake, Triaged)
                | (Triaged, Investigating)
                | (Investigating, PendingInfo)
                | (PendingInfo, Investigating)
                | (Investigating, Escalated)
                | (Escalated, Investigating)
                | (Investigating, Resolved)
                | (Escalated, Resolved)
                | (Resolved, Closed)
                | (Resolved, Investigating) // reopen on QA failure
                // allow re-triage / direct escalation from triage
                | (Triaged, Escalated)
                | (Intake, Escalated)
        )
    }

    pub fn transition(&self, id: &str, actor: &str, to: CaseStatus) -> Result<Case, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        if c.status == to {
            return Err(format!("Case already in status {:?}", to));
        }
        if !Self::can_transition(c.status, to) {
            return Err(format!("Invalid transition {:?} → {:?}", c.status, to));
        }
        let from = c.status;
        c.status = to;
        Self::audit(c, actor, "transition", format!("{from:?} → {to:?}"));
        Self::refresh_sla(c);
        Ok(c.clone())
    }

    pub fn assign(&self, id: &str, actor: &str, assignee: &str) -> Result<Case, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        c.assignee = Some(assignee.to_string());
        Self::audit(c, actor, "assign", assignee);
        Ok(c.clone())
    }

    // ── notes / evidence / tasks / links ──────────────────────────────────

    pub fn add_note(&self, id: &str, visibility: NoteVisibility, author: &str, body: &str) -> Result<Note, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        let note = Note {
            id: format!("N-{}", &Uuid::new_v4().simple().to_string()[..8]),
            visibility,
            author: author.to_string(),
            body: body.to_string(),
            created_at: Utc::now(),
        };
        c.notes.push(note.clone());
        Self::audit(c, author, "add_note", format!("{:?}", visibility));
        Ok(note)
    }

    pub fn add_evidence(&self, id: &str, actor: &str, kind: &str, description: &str, uri: &str) -> Result<Evidence, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        let ev = Evidence {
            id: format!("EV-{}", &Uuid::new_v4().simple().to_string()[..8]),
            kind: kind.to_string(),
            description: description.to_string(),
            uri: uri.to_string(),
            added_by: actor.to_string(),
            added_at: Utc::now(),
        };
        c.evidence.push(ev.clone());
        Self::audit(c, actor, "add_evidence", format!("{kind}: {uri}"));
        Ok(ev)
    }

    pub fn add_task(&self, id: &str, actor: &str, description: &str, assignee: Option<String>, due_hours: Option<i64>) -> Result<Task, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        let task = Task {
            id: format!("T-{}", &Uuid::new_v4().simple().to_string()[..8]),
            description: description.to_string(),
            assignee,
            done: false,
            due_at: due_hours.map(|h| Utc::now() + Duration::hours(h)),
            created_at: Utc::now(),
            completed_at: None,
        };
        c.tasks.push(task.clone());
        Self::audit(c, actor, "add_task", description);
        Ok(task)
    }

    pub fn complete_task(&self, id: &str, actor: &str, task_id: &str) -> Result<Task, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        let t = c.tasks.iter_mut().find(|t| t.id == task_id).ok_or_else(|| format!("Task not found: {task_id}"))?;
        t.done = true;
        t.completed_at = Some(Utc::now());
        let done = t.clone();
        Self::audit(c, actor, "complete_task", task_id);
        Ok(done)
    }

    pub fn link_entity(&self, id: &str, actor: &str, entity_type: &str, entity_ref: &str, label: Option<String>) -> Result<Case, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        c.linked_entities.push(LinkedEntity {
            entity_type: entity_type.to_string(),
            entity_ref: entity_ref.to_string(),
            label,
        });
        Self::audit(c, actor, "link_entity", format!("{entity_type}:{entity_ref}"));
        Ok(c.clone())
    }

    // ── closure ────────────────────────────────────────────────────────

    pub fn close_case(&self, id: &str, actor: &str, disposition: Disposition, summary: &str) -> Result<Case, String> {
        let mut cases = self.cases.lock().unwrap();
        let c = cases.get_mut(id).ok_or_else(|| format!("Case not found: {id}"))?;
        if matches!(c.status, CaseStatus::Closed) {
            return Err("Case already closed".into());
        }
        let open_tasks = c.tasks.iter().filter(|t| !t.done).count();
        if open_tasks > 0 {
            return Err(format!("Cannot close: {open_tasks} open task(s) remain"));
        }
        c.status = CaseStatus::Closed;
        c.disposition = Some(disposition);
        c.resolution_summary = Some(summary.to_string());
        c.closed_at = Some(Utc::now());
        Self::audit(c, actor, "close", format!("{disposition:?}: {summary}"));
        Ok(c.clone())
    }

    // ── audit ────────────────────────────────────────────────────────

    pub fn get_audit_trail(&self, id: &str) -> Option<Vec<AuditEntry>> {
        self.cases.lock().unwrap().get(id).map(|c| c.audit_trail.clone())
    }

    // ── triage rules + classification ─────────────────────────────────

    pub fn add_triage_rule(&self, rule: TriageRule) {
        self.triage_rules.lock().unwrap().push(rule);
    }

    /// Classify free text against triage rules. Returns
    /// (case_type, queue, priority, severity, confidence).
    pub fn classify(&self, text: &str) -> (CaseType, String, Priority, Severity, f64) {
        let lower = text.to_lowercase();
        let rules = self.triage_rules.lock().unwrap();
        let mut best: Option<(&TriageRule, usize)> = None;
        for rule in rules.iter() {
            let hits = rule.keywords.iter().filter(|k| lower.contains(&k.to_lowercase())).count();
            if hits > 0 && best.as_ref().is_none_or(|(_, b)| hits > *b) {
                best = Some((rule, hits));
            }
        }
        match best {
            Some((r, hits)) => {
                let denom = r.keywords.len().max(1) as f64;
                let confidence = (hits as f64 / denom).min(1.0);
                (r.case_type, r.queue.clone(), r.priority, r.severity, confidence)
            }
            None => (CaseType::General, "General Intake".to_string(), Priority::Medium, Severity::Minor, 0.0),
        }
    }

    pub fn dedupe_candidate(&self, text: &str) -> Option<Case> {
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower.split_whitespace().filter(|w| w.len() > 3).collect();
        if words.is_empty() {
            return None;
        }
        let cases = self.cases.lock().unwrap();
        cases
            .values()
            .filter(|c| !matches!(c.status, CaseStatus::Closed))
            .find(|c| {
                let doc = format!("{} {}", c.title, c.description).to_lowercase();
                let matches = words.iter().filter(|w| doc.contains(**w)).count();
                (matches as f64 / words.len() as f64) >= 0.4
            })
            .cloned()
    }

    // ── seed demo data across domains ────────────────────────────────

    fn seed(&self) {
        let c1 = self.create_case(
            Domain::Banking,
            CaseType::AmlInvestigation,
            "Structuring pattern on account ACCT-8841".into(),
            "Transaction monitoring flagged 9 cash deposits just under $10k over 5 days on account ACCT-8841.".into(),
            Priority::High,
            Severity::Major,
            "acct:ACCT-8841".into(),
            "tm-system".into(),
            "AML Investigations".into(),
        );
        let _ = self.link_entity(&c1.id, "tm-system", "account", "ACCT-8841", Some("Primary checking".into()));

        let c2 = self.create_case(
            Domain::Insurance,
            CaseType::RegulatoryComplaint,
            "DOI complaint: delayed claim payment".into(),
            "State Department of Insurance forwarded a complaint about claim CLM-5532 payment delays.".into(),
            Priority::High,
            Severity::Major,
            "policy:POL-2231".into(),
            "doi-portal".into(),
            "Regulatory Affairs".into(),
        );
        let _ = self.add_evidence(&c2.id, "doi-portal", "complaint_doc", "DOI complaint PDF", "store://doi/CMP-2231.pdf");

        let _c3 = self.create_case(
            Domain::Pharmaceuticals,
            CaseType::GxpDeviation,
            "Out-of-spec result batch BATCH-7790".into(),
            "QC reported OOS dissolution result for batch BATCH-7790 during stability testing.".into(),
            Priority::Critical,
            Severity::Critical,
            "batch:BATCH-7790".into(),
            "qc-lab".into(),
            "Quality Assurance".into(),
        );

        let _c4 = self.create_case(
            Domain::EnergyUtilities,
            CaseType::EnergyTheft,
            "Suspected meter tampering at meter MTR-3310".into(),
            "Consumption dropped 80% month-over-month with signs of tampering at meter MTR-3310.".into(),
            Priority::Medium,
            Severity::Minor,
            "meter:MTR-3310".into(),
            "amr-analytics".into(),
            "Revenue Protection".into(),
        );
    }
}

/// Default triage rules covering the supported domains/agents.
fn default_triage_rules() -> Vec<TriageRule> {
    vec![
        TriageRule { keywords: vec!["structuring".into(), "launder".into(), "cash deposit".into(), "suspicious".into(), "aml".into()], case_type: CaseType::AmlInvestigation, queue: "AML Investigations".into(), priority: Priority::High, severity: Severity::Major },
        TriageRule { keywords: vec!["chargeback".into(), "dispute".into(), "unauthorized".into(), "fraud charge".into()], case_type: CaseType::FraudDispute, queue: "Fraud Disputes".into(), priority: Priority::High, severity: Severity::Major },
        TriageRule { keywords: vec!["theft".into(), "tamper".into(), "meter".into(), "bypass".into()], case_type: CaseType::EnergyTheft, queue: "Revenue Protection".into(), priority: Priority::Medium, severity: Severity::Minor },
        TriageRule { keywords: vec!["complaint".into(), "grievance".into(), "patient".into(), "care".into()], case_type: CaseType::PatientComplaint, queue: "Patient Relations".into(), priority: Priority::Medium, severity: Severity::Minor },
        TriageRule { keywords: vec!["doi".into(), "regulator".into(), "department of insurance".into()], case_type: CaseType::RegulatoryComplaint, queue: "Regulatory Affairs".into(), priority: Priority::High, severity: Severity::Major },
        TriageRule { keywords: vec!["siu".into(), "staged".into(), "ring".into(), "claim fraud".into()], case_type: CaseType::SiuFraud, queue: "SIU".into(), priority: Priority::High, severity: Severity::Major },
        TriageRule { keywords: vec!["injury".into(), "spill".into(), "ehs".into(), "near miss".into(), "incident".into()], case_type: CaseType::EhsIncident, queue: "EHS".into(), priority: Priority::High, severity: Severity::Major },
        TriageRule { keywords: vec!["deviation".into(), "out-of-spec".into(), "oos".into(), "gxp".into(), "capa".into()], case_type: CaseType::GxpDeviation, queue: "Quality Assurance".into(), priority: Priority::Critical, severity: Severity::Critical },
        TriageRule { keywords: vec!["adverse event".into(), "side effect".into(), "pharmacovigilance".into(), "reaction".into()], case_type: CaseType::PharmacovigilanceCase, queue: "Pharmacovigilance".into(), priority: Priority::High, severity: Severity::Major },
    ]
}
