//! Provider publication journal, in the review database and transaction.
//!
//! Locators and object identities are opaque adapter evidence. They neither
//! restore provider access nor claim a POSIX compare-and-swap guarantee. The
//! first adapter currently limits this protocol to an existing review's same
//! path text save; later URI adapters can keep these durable states unchanged.
use super::*;
use sha2::{Digest, Sha256};

const MAX_PROVIDER_BYTES: usize = 32 * 1024 * 1024;
const MAX_PROVIDER_RECORDS: i64 = 4096;
const MAX_IDENTITY_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ProviderPhase {
    Prepared,
    PublicationUnknown,
    Complete,
    Aborted,
}

impl ProviderPhase {
    fn name(self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::PublicationUnknown => "publication_unknown",
            Self::Complete => "complete",
            Self::Aborted => "aborted",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct ProviderIntentMarker {
    pub(super) operation_id: String,
    pub(super) phase: ProviderPhase,
}

impl ProviderIntentMarker {
    pub(super) fn public_status(&self, observation: Option<&str>) -> Value {
        let mut status = json!({"operation_id":self.operation_id,"phase":self.phase,
            "retained":true,"can_retry_write":false,"verified":self.phase==ProviderPhase::Complete});
        if let Some(observation) = observation {
            status["observation"] = json!(observation);
        }
        status
    }
}

/// Only the authenticated file adapter supplies this plan, after its original
/// coordinated read and round-trip check. No review JSON action accepts bytes.
pub(crate) struct ProviderSavePlan {
    pub provider_kind: String,
    pub provider_locator: String,
    pub source_identity: String,
    pub source_bytes: Vec<u8>,
    pub target_bytes: Vec<u8>,
}

pub(crate) struct ProviderSaveBinding {
    pub provider_kind: String,
    pub provider_locator: String,
    pub source_identity: String,
    pub source_revision: String,
}

/// Expected evidence from a completed private journal record. This is not a
/// publication permit or a file-access grant, and cannot be supplied by JSON.
pub(crate) struct CompletedProviderSaveBinding {
    pub after_identity: String,
    pub target_revision: String,
}

pub(crate) enum ProviderSaveObservation {
    Unavailable,
    Missing,
    Present {
        provider_locator: String,
        identity: String,
        bytes: Vec<u8>,
    },
}

/// Issued exactly once, after the FULL transaction committing the unknown
/// publication state. There is no Clone, Deserialize or restart constructor.
pub(crate) struct PublicationPermit {
    document_id: String,
    operation_id: String,
    provider_locator: String,
    source_identity: String,
    target_revision: String,
    target_bytes: Vec<u8>,
}

impl PublicationPermit {
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.target_bytes
    }

    pub(crate) fn operation_id(&self) -> &str {
        &self.operation_id
    }

    /// The adapter calls this only after its coordinator returned normally,
    /// using the stable after observation made inside that same accessor.
    /// Consuming the permit prevents a second write attempt or forged replay.
    pub(crate) fn verify_after_coordinator(
        self,
        provider_locator: &str,
        after_identity: &str,
        after_bytes: &[u8],
    ) -> Result<VerifiedCoordinatorReceipt, &'static str> {
        opaque(after_identity, MAX_IDENTITY_BYTES)?;
        if self.provider_locator != provider_locator
            || self.target_bytes != after_bytes
            || raw_revision(after_bytes) != self.target_revision
        {
            return Err("provider_save_recovery_pending");
        }
        Ok(VerifiedCoordinatorReceipt {
            document_id: self.document_id,
            operation_id: self.operation_id,
            provider_locator: self.provider_locator,
            source_identity: self.source_identity,
            target_revision: self.target_revision,
            after_identity: after_identity.into(),
        })
    }
}

/// Not constructible through JSON, or without consuming a publication permit.
pub(crate) struct VerifiedCoordinatorReceipt {
    document_id: String,
    operation_id: String,
    provider_locator: String,
    source_identity: String,
    target_revision: String,
    after_identity: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct ProviderRecord {
    operation_id: String,
    document_id: String,
    fingerprint: String,
    phase: ProviderPhase,
    provider_kind: String,
    provider_locator: String,
    source_identity: String,
    source_revision: String,
    target_revision: String,
    source_text_revision: String,
    target_text_revision: String,
    source_encoding: String,
    source_line_ending: String,
    // The complete existing intent includes restoration/resource identities,
    // review generation and revision. Byte snapshots are separate SQL BLOBs.
    intent: SaveIntent,
    reserved_bytes: usize,
    observation: Option<String>,
    observed_identity: Option<String>,
    observed_revision: Option<String>,
    after_identity: Option<String>,
    receipt: Option<Value>,
}

fn opaque(value: &str, limit: usize) -> Result<(), &'static str> {
    if value.is_empty() || value.len() > limit || value.chars().any(char::is_control) {
        return Err("review_invalid_request");
    }
    Ok(())
}

fn operation_id(value: &str) -> Result<(), &'static str> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'-' | b'_'))
    {
        return Err("review_invalid_request");
    }
    Ok(())
}

fn raw_revision(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn ending(text: &str) -> &'static str {
    let mut lf = false;
    let mut crlf = false;
    let mut cr = false;
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' {
            if bytes.get(index + 1) == Some(&b'\n') {
                crlf = true;
                index += 1;
            } else {
                cr = true;
            }
        } else if bytes[index] == b'\n' {
            lf = true;
        }
        index += 1;
    }
    if usize::from(lf) + usize::from(crlf) + usize::from(cr) > 1 {
        "mixed"
    } else if crlf {
        "crlf"
    } else if cr {
        "cr"
    } else {
        "lf"
    }
}

fn load_record(
    tx: &Transaction<'_>,
    id: &str,
    operation: &str,
) -> Result<ProviderRecord, &'static str> {
    operation_id(operation)?;
    let (document, state, payload) =
        review_store::provider_save(tx, operation)?.ok_or("provider_save_not_found")?;
    if document != id {
        return Err("provider_save_not_found");
    }
    ensure_text_context(tx, &payload)?;
    let record: ProviderRecord =
        serde_json::from_str(&payload).map_err(|_| "review_persistence_failed")?;
    if record.document_id != document
        || record.operation_id != operation
        || record.phase.name() != state
    {
        return Err("review_persistence_failed");
    }
    Ok(record)
}

fn update_record(tx: &Transaction<'_>, record: &ProviderRecord) -> Result<(), &'static str> {
    let payload = serde_json::to_string(record).map_err(|_| "review_persistence_failed")?;
    review_store::update_provider_save(
        tx,
        &record.operation_id,
        record.phase.name(),
        &payload,
        record.reserved_bytes,
    )
}

fn update_with_reserved_growth(
    tx: &Transaction<'_>,
    record: &mut ProviderRecord,
    before: usize,
) -> Result<(), &'static str> {
    // Phase/observation metadata spends the capacity reserved at prepare.
    // Keeping the old reservation while adding that metadata would charge it
    // twice and could reject the barrier at an otherwise exactly full budget.
    record.reserved_bytes = 0;
    update_record(tx, record)?;
    record.reserved_bytes = before
        .checked_sub(review_store::used_bytes(tx)?)
        .ok_or("review_budget")?;
    update_record(tx, record)?;
    let used = review_store::used_bytes(tx)?;
    if used > before {
        // JSON's reserved_bytes decimal representation also occupies bytes.
        record.reserved_bytes = record
            .reserved_bytes
            .checked_sub(used - before)
            .ok_or("review_budget")?;
        update_record(tx, record)?;
    }
    Ok(())
}

fn marker(record: &ProviderRecord) -> ProviderIntentMarker {
    ProviderIntentMarker {
        operation_id: record.operation_id.clone(),
        phase: record.phase,
    }
}

fn active_intent(document: &Document, record: &ProviderRecord) -> Result<SaveIntent, &'static str> {
    let intent = document
        .save_intent
        .as_ref()
        .ok_or("provider_save_recovery_pending")?;
    let active = intent
        .provider_save
        .as_ref()
        .ok_or("provider_save_recovery_pending")?;
    if active.operation_id != record.operation_id
        || active.phase != record.phase
        || intent.intent_id != record.intent.intent_id
        || intent.generation != document.generation
        || intent.review_revision != document.review_revision
        || intent.content != document.content
        || intent.disk_revision != record.source_revision
        || intent.expected_disk_revision != record.target_revision
    {
        return Err("provider_save_recovery_pending");
    }
    if serde_json::to_string(intent).map_err(|_| "review_persistence_failed")?
        != serde_json::to_string(&record.intent).map_err(|_| "review_persistence_failed")?
    {
        return Err("provider_save_recovery_pending");
    }
    Ok(intent.clone())
}

fn pending_response(record: &ProviderRecord) -> Value {
    json!({"ok":false,"saved":false,"document_id":record.document_id,
        "error_code":"provider_save_recovery_pending",
        "provider_save":marker(record).public_status(record.observation.as_deref())})
}

pub(super) fn retain_on_open(
    tx: &Transaction<'_>,
    document: &mut Document,
    marker: &ProviderIntentMarker,
) -> Result<(), &'static str> {
    let before = review_store::used_bytes(tx)?;
    let mut record = load_record(tx, &document.document_id, &marker.operation_id)?;
    active_intent(document, &record)?;
    document.recovery = Some(json!({"reason":"provider_save_recovery_pending",
        "operation_id":marker.operation_id,"phase":marker.phase}));
    persist(tx, document)?;
    update_with_reserved_growth(tx, &mut record, before)
}

fn complete_response(document: &Document, record: &ProviderRecord) -> Value {
    let mut review = snapshot(document);
    if let Some(object) = review.as_object_mut() {
        object.remove("path");
        object.remove("save_intent");
        object.remove("recovery");
    }
    review["provider_save"] = marker(record).public_status(None);
    let saved_source = match record.intent.line_ending.as_str() {
        "crlf" => record.intent.saved_content.replace('\n', "\r\n"),
        "cr" => record.intent.saved_content.replace('\n', "\r"),
        _ => record.intent.saved_content.clone(),
    };
    json!({"ok":true,"saved":true,"document_id":document.document_id,
        "revision":document_transaction::revision(&saved_source),"encoding":record.intent.encoding,
        "line_ending":record.intent.line_ending,"saved_content":saved_source,
        "review_edit_steps":[],"review":review,"provider_save":marker(record).public_status(None)})
}

fn aborted_response(document: &Document, record: &ProviderRecord) -> Value {
    let mut review = snapshot(document);
    if let Some(object) = review.as_object_mut() {
        object.remove("path");
        object.remove("save_intent");
    }
    json!({"ok":false,"saved":false,"document_id":document.document_id,
        "error_code":"provider_save_aborted","review":review,
        "provider_save":marker(record).public_status(None)})
}

impl Service {
    pub(crate) fn completed_provider_save_binding(
        &self,
        document_id: &str,
        operation: &str,
        provider_locator: &str,
    ) -> Result<CompletedProviderSaveBinding, &'static str> {
        opaque(document_id, 128)?;
        operation_id(operation)?;
        opaque(provider_locator, 32768)?;
        self.store.read_only(|tx| with_text_context(tx, || {
            let record = load_record(tx, document_id, operation)?;
            let rejected = "provider_save_verification_failed";
            if record.provider_kind != "ios_file_provider" || record.phase != ProviderPhase::Complete
                || record.provider_locator != provider_locator
            { return Err(rejected); }
            let receipt = record.receipt.as_ref().ok_or(rejected)?;
            if receipt["ok"] != true || receipt["saved"] != true
                || receipt["document_id"].as_str() != Some(document_id)
                || receipt["review"]["document_id"].as_str() != Some(document_id)
                || receipt["provider_save"]["operation_id"].as_str() != Some(operation)
                || receipt["provider_save"]["phase"] != "complete"
                || receipt["provider_save"]["verified"] != true
            { return Err(rejected); }
            let after_identity = record.after_identity.ok_or(rejected)?;
            opaque(&after_identity, MAX_IDENTITY_BYTES)?;
            if record.target_revision.len() != 64
                || !record.target_revision.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            { return Err(rejected); }
            Ok(CompletedProviderSaveBinding { after_identity, target_revision: record.target_revision })
        }))
    }

    pub(crate) fn prepare_provider_save(
        &self,
        request: &Value,
        plan: ProviderSavePlan,
    ) -> Result<Value, &'static str> {
        let operation = string(request, "operation_id")?;
        operation_id(operation)?;
        opaque(&plan.provider_kind, 128)?;
        opaque(&plan.provider_locator, 32768)?;
        opaque(&plan.source_identity, MAX_IDENTITY_BYTES)?;
        if plan
            .source_bytes
            .len()
            .saturating_add(plan.target_bytes.len())
            > MAX_PROVIDER_BYTES
        {
            return Err("review_budget");
        }
        let source_revision = raw_revision(&plan.source_bytes);
        let target_revision = raw_revision(&plan.target_bytes);
        let (source_text, source_encoding) =
            crate::text_encoding::detect_and_decode(&plan.source_bytes);
        if crate::text_encoding::encode(&source_text, source_encoding)
            .map_err(|_| "encoding_unrepresentable")?
            != plan.source_bytes
        {
            return Err("provider_save_round_trip_failed");
        }
        let source_ending = ending(&source_text);
        if source_ending == "mixed" && plan.source_bytes != plan.target_bytes {
            return Err("provider_save_mixed_line_endings");
        }
        let normalized_target = normalize(string(request, "saved_content")?);
        let requested_encoding = string(request, "encoding")?;
        if crate::text_encoding::canonical_name(requested_encoding) != Some(source_encoding) {
            return Err("provider_save_encoding_changed");
        }
        let line_ending = string(request, "line_ending")?.to_ascii_lowercase();
        let target_text = match line_ending.as_str() {
            "lf" => normalized_target.clone(),
            "crlf" => normalized_target.replace('\n', "\r\n"),
            "cr" => normalized_target.replace('\n', "\r"),
            _ => return Err("review_invalid_request"),
        };
        if (source_ending != "mixed"
            && source_text.contains(['\r', '\n'])
            && source_ending != line_ending)
            || crate::text_encoding::encode(&target_text, source_encoding)
                .map_err(|_| "encoding_unrepresentable")?
                != plan.target_bytes
            || source_revision != string(request, "disk_revision")?
            || target_revision != string(request, "expected_disk_revision")?
        {
            return Err("review_save_conflict");
        }
        let fingerprint = document_transaction::revision(&canonical(&json!({
            "request":request,"provider_kind":plan.provider_kind,"provider_locator":plan.provider_locator,
            "source_identity":plan.source_identity,"source_revision":source_revision,"target_revision":target_revision
        })).to_string());
        self.store.run(|tx| {
            with_text_context(tx, || {
                let id = string(request, "document_id")?;
                if let Some((old_document, _, _)) = review_store::provider_save(tx, operation)? {
                    if old_document != id {
                        return Err("review_call_conflict");
                    }
                    let record = load_record(tx, id, operation)?;
                    if record.fingerprint != fingerprint {
                        return Err("review_call_conflict");
                    }
                    return if matches!(record.phase, ProviderPhase::Complete | ProviderPhase::Aborted) {
                        record.receipt.ok_or("review_persistence_failed")
                    } else {
                        let mut value = snapshot(&load(tx, id)?);
                        value["provider_save"] =
                            marker(&record).public_status(record.observation.as_deref());
                        Ok(value)
                    };
                }
                let mut document = load(tx, id)?;
                cas(&document, request)?;
                if document.rename_intent.is_some()
                    || review_store::pending_rename_at(tx, &document.path)?.is_some()
                {
                    return Err("rename_recovery_pending");
                }
                if document.recovery.is_some() {
                    return Err("review_needs_recovery");
                }
                if document.save_intent.is_some() {
                    return Err("review_save_in_progress");
                }
                // Keep the first vertical slice narrow: no relocation, save-time
                // content rewrite or unproved resource recovery projection.
                if document.path.starts_with("draft:")
                    || string(request, "target_path")? != document.path
                    || normalized_target != document.content
                    || request
                        .get("target_disk_revision")
                        .and_then(Value::as_str)
                        .is_some_and(|revision| revision != source_revision)
                {
                    return Err("review_save_conflict");
                }
                let count: i64 = tx
                    .query_row("SELECT COUNT(*) FROM review_provider_saves", [], |row| {
                        row.get(0)
                    })
                    .map_err(|_| "review_persistence_failed")?;
                if count >= MAX_PROVIDER_RECORDS {
                    return Err("review_budget");
                }
                prepare_save(tx, &mut document, request)?;
                let intent = document
                    .save_intent
                    .as_mut()
                    .ok_or("review_persistence_failed")?;
                if intent.edit_steps.iter().any(|step| !step.is_empty())
                    || !intent.restore_projections.is_empty()
                    || !intent.history_projections.is_empty()
                {
                    return Err("review_asset_relocation_required");
                }
                intent.provider_save = Some(ProviderIntentMarker {
                    operation_id: operation.into(),
                    phase: ProviderPhase::Prepared,
                });
                let mut record = ProviderRecord {
                    operation_id: operation.into(),
                    document_id: id.into(),
                    fingerprint,
                    phase: ProviderPhase::Prepared,
                    provider_kind: plan.provider_kind,
                    provider_locator: plan.provider_locator,
                    source_identity: plan.source_identity,
                    source_revision,
                    target_revision,
                    source_text_revision: document_transaction::revision(&normalize(&source_text)),
                    target_text_revision: document_transaction::revision(&normalized_target),
                    source_encoding: source_encoding.into(),
                    source_line_ending: source_ending.into(),
                    intent: intent.clone(),
                    reserved_bytes: 0,
                    observation: None,
                    observed_identity: None,
                    observed_revision: None,
                    after_identity: None,
                    receipt: None,
                };
                persist(tx, &document)?;
                let payload =
                    serde_json::to_string(&record).map_err(|_| "review_persistence_failed")?;
                review_store::insert_provider_save(
                    tx,
                    operation,
                    id,
                    record.phase.name(),
                    &payload,
                    &plan.source_bytes,
                    &plan.target_bytes,
                    0,
                )?;
                let before = review_store::used_bytes(tx)?;
                tx.execute_batch("SAVEPOINT review_provider_preflight")
                    .map_err(|_| "review_persistence_failed")?;
                let completion = (|| {
                    let mut projected = document.clone();
                    let mut completed = record.clone();
                    finish_intent(tx, &mut projected, &record.intent, &record.target_revision)?;
                    persist(tx, &projected)?;
                    completed.phase = ProviderPhase::Complete;
                    completed.after_identity = Some("x".repeat(MAX_IDENTITY_BYTES));
                    completed.receipt = Some(complete_response(&projected, &completed));
                    update_record(tx, &completed)?;
                    review_store::used_bytes(tx)
                })();
                tx.execute_batch(
                    "ROLLBACK TO review_provider_preflight; RELEASE review_provider_preflight",
                )
                .map_err(|_| "review_persistence_failed")?;
                // Reserve completion plus the maximum bounded observation and
                // phase change before the publication capability can be issued.
                record.reserved_bytes = completion?
                    .saturating_sub(before)
                    .saturating_add(MAX_IDENTITY_BYTES + 16384);
                update_record(tx, &record)?;
                let mut value = snapshot(&document);
                value["intent_id"] = json!(record.intent.intent_id);
                value["durable"] = json!(true);
                Ok(value)
            })
        })
    }

    pub(crate) fn begin_provider_publication(
        &self,
        document_id: &str,
        operation: &str,
        provider_locator: &str,
        source_identity: &str,
        observed_raw_revision: &str,
    ) -> Result<PublicationPermit, &'static str> {
        self.store.run(|tx| with_text_context(tx, || {
            let mut record = load_record(tx, document_id, operation)?;
            if record.phase != ProviderPhase::Prepared { return Err("provider_save_recovery_pending"); }
            let before = review_store::used_bytes(tx)?;
            if provider_locator != record.provider_locator || source_identity != record.source_identity
                || observed_raw_revision != record.source_revision
            { return Err("review_save_conflict"); }
            let mut document = load(tx, document_id)?;
            let intent = active_intent(&document, &record)?;
            crate::document_assets::verify_resource_receipts(Path::new(&intent.target_path), &intent.resource_receipts)
                .map_err(|_| "provider_save_recovery_pending")?;
            let (source_bytes, target_bytes) = review_store::provider_save_bytes(tx, operation)?;
            if raw_revision(&source_bytes) != record.source_revision || raw_revision(&target_bytes) != record.target_revision {
                return Err("review_persistence_failed");
            }
            record.phase = ProviderPhase::PublicationUnknown;
            document.save_intent.as_mut().ok_or("review_persistence_failed")?.provider_save = Some(marker(&record));
            record.intent.provider_save = Some(marker(&record));
            document.recovery = Some(json!({"reason":"provider_save_recovery_pending","operation_id":operation,"phase":"publication_unknown"}));
            persist(tx, &document)?;
            update_with_reserved_growth(tx, &mut record, before)?;
            Ok(PublicationPermit { document_id: document_id.into(), operation_id: operation.into(),
                provider_locator: record.provider_locator, source_identity: record.source_identity,
                target_revision: record.target_revision, target_bytes })
        }))
    }

    pub(crate) fn finish_provider_save(
        &self,
        receipt: VerifiedCoordinatorReceipt,
    ) -> Result<Value, &'static str> {
        self.store.run(|tx| {
            with_text_context(tx, || {
                let mut record = load_record(tx, &receipt.document_id, &receipt.operation_id)?;
                if record.phase != ProviderPhase::PublicationUnknown
                    || receipt.provider_locator != record.provider_locator
                    || receipt.source_identity != record.source_identity
                    || receipt.target_revision != record.target_revision
                {
                    return Err("provider_save_recovery_pending");
                }
                let mut document = load(tx, &receipt.document_id)?;
                let intent = active_intent(&document, &record)?;
                crate::document_assets::verify_resource_receipts(
                    Path::new(&intent.target_path),
                    &intent.resource_receipts,
                )
                .map_err(|_| "provider_save_recovery_pending")?;
                finish_intent(tx, &mut document, &intent, &record.target_revision)?;
                persist(tx, &document)?;
                record.phase = ProviderPhase::Complete;
                record.after_identity = Some(receipt.after_identity);
                record.reserved_bytes = 0;
                let response = complete_response(&document, &record);
                record.receipt = Some(response.clone());
                update_record(tx, &record)?;
                Ok(response)
            })
        })
    }

    pub(crate) fn provider_save_status(
        &self,
        document_id: &str,
        operation: &str,
    ) -> Result<Value, &'static str> {
        self.store.run(|tx| {
            with_text_context(tx, || {
                let record = load_record(tx, document_id, operation)?;
                if matches!(record.phase, ProviderPhase::Complete | ProviderPhase::Aborted) {
                    record.receipt.ok_or("review_persistence_failed")
                } else {
                    Ok(pending_response(&record))
                }
            })
        })
    }

    /// End only an existing, durably Prepared operation. The same SQLite
    /// transaction serializes this decision with begin_provider_publication:
    /// either this tombstone wins, or publication is already Unknown and must
    /// remain protected. Never turn a missing/in-flight request into an abort.
    pub(crate) fn abort_prepared_provider_save(
        &self,
        document_id: &str,
        operation: &str,
    ) -> Result<Value, &'static str> {
        self.store.run(|tx| {
            with_text_context(tx, || {
                let mut record = load_record(tx, document_id, operation)?;
                match record.phase {
                    ProviderPhase::Complete | ProviderPhase::Aborted => {
                        return record.receipt.ok_or("review_persistence_failed");
                    }
                    ProviderPhase::PublicationUnknown => return Ok(pending_response(&record)),
                    ProviderPhase::Prepared => (),
                }
                let mut document = load(tx, document_id)?;
                let intent = active_intent(&document, &record)?;
                if document.recovery.as_ref().is_some_and(|recovery|
                    recovery["reason"] != "provider_save_recovery_pending"
                        || recovery["operation_id"].as_str() != Some(operation))
                {
                    return Err("provider_save_recovery_pending");
                }
                abort_save(tx, &mut document, &json!({"intent_id":intent.intent_id}))?;
                persist(tx, &document)?;
                record.phase = ProviderPhase::Aborted;
                record.reserved_bytes = 0;
                let response = aborted_response(&document, &record);
                record.receipt = Some(response.clone());
                // Retain the operation and both byte plans. A delayed request
                // for this ID must see Aborted rather than start a fresh write.
                update_record(tx, &record)?;
                Ok(response)
            })
        })
    }

    /// Reading this private binding does not grant access. Recovery must obtain
    /// a fresh host scope/lease before its coordinated provider observation.
    pub(crate) fn provider_save_binding(
        &self,
        document_id: &str,
        operation: &str,
    ) -> Result<ProviderSaveBinding, &'static str> {
        self.store.run(|tx| {
            with_text_context(tx, || {
                let record = load_record(tx, document_id, operation)?;
                Ok(ProviderSaveBinding {
                    provider_kind: record.provider_kind,
                    provider_locator: record.provider_locator,
                    source_identity: record.source_identity,
                    source_revision: record.source_revision,
                })
            })
        })
    }

    pub(crate) fn observe_provider_save(
        &self,
        document_id: &str,
        operation: &str,
        observation: ProviderSaveObservation,
    ) -> Result<Value, &'static str> {
        self.store.run(|tx| {
            with_text_context(tx, || {
                let mut record = load_record(tx, document_id, operation)?;
                if matches!(record.phase, ProviderPhase::Complete | ProviderPhase::Aborted) {
                    return record.receipt.ok_or("review_persistence_failed");
                }
                let before = review_store::used_bytes(tx)?;
                record.observed_identity = None;
                record.observed_revision = None;
                let state = match observation {
                    ProviderSaveObservation::Unavailable => "unavailable",
                    ProviderSaveObservation::Missing => "missing",
                    ProviderSaveObservation::Present {
                        provider_locator,
                        identity,
                        bytes,
                    } => {
                        opaque(&identity, MAX_IDENTITY_BYTES)?;
                        if bytes.len() > MAX_PROVIDER_BYTES {
                            return Err("review_budget");
                        }
                        let revision = raw_revision(&bytes);
                        let state = if provider_locator != record.provider_locator {
                            "conflict"
                        } else if revision == record.target_revision {
                            "intended_bytes_present"
                        } else if revision == record.source_revision
                            && identity == record.source_identity
                        {
                            "original_bytes_present"
                        } else {
                            "conflict"
                        };
                        record.observed_identity = Some(identity);
                        record.observed_revision = Some(revision);
                        state
                    }
                };
                record.observation = Some(state.into());
                update_with_reserved_growth(tx, &mut record, before)?;
                Ok(pending_response(&record))
            })
        })
    }
}

#[cfg(test)]
#[path = "review_provider_save_tests.rs"]
mod tests;
