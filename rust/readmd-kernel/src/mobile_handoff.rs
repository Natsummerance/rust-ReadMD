//! Explicit, one-document LAN handoff. This is not the desktop HTTP listener.
//!
//! TLS 1.3 and RFC 7250 mutual raw-public-key authentication are provided by the
//! already-locked rustls re-export in ureq. The initial receiver must pin the
//! sender key from the invitation. A TLS-exporter comparison code must then be
//! explicitly approved by BOTH local users before any document is released.
//! No bearer secrets, disabled signature checks, directory routes or source writes.
//! Durable snapshots and returns live outside ordinary resource/cache cleanup.
use crate::{
    server::{Request, Response},
    ApiError, ApiResult, App,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use ureq::rustls::{
    self,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    pki_types::{
        CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, SubjectPublicKeyInfoDer,
        UnixTime,
    },
    server::danger::{ClientCertVerified, ClientCertVerifier},
    DigitallySignedStruct, SignatureScheme,
};

const PROTOCOL: &str = "readmd-handoff-tls13-rpk-v1";
const ALPN: &[u8] = b"readmd-handoff/1";
pub(crate) const MAX_CONTENT: usize = 8 * 1024 * 1024;
const MAX_ASSET: usize = 8 * 1024 * 1024;
const MAX_ASSETS: usize = 16 * 1024 * 1024;
const MAX_WIRE: usize = 32 * 1024 * 1024;
const MAX_PENDING_PAIRINGS: usize = 64;
const ED25519_PK8_PREFIX: &[u8] = &[
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];
const ED25519_SPKI_PREFIX: &[u8] = &[
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

fn error(code: &'static str) -> ApiError {
    ApiError::new(422, code)
}
fn storage<T>(_: T) -> ApiError {
    ApiError::new(507, "handoff_storage")
}
fn network<T>(_: T) -> ApiError {
    ApiError::new(503, "handoff_network_or_identity")
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn ident(value: &str) -> ApiResult<&str> {
    if uuid::Uuid::parse_str(value)
        .ok()
        .is_some_and(|id| id.to_string() == value)
    {
        Ok(value)
    } else {
        Err(error("handoff_invalid_id"))
    }
}
fn text<'a>(v: &'a Value, key: &str) -> ApiResult<&'a str> {
    v[key].as_str().ok_or_else(|| error("handoff_invalid"))
}
fn valid_name(name: &str, image: bool) -> bool {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    !name.is_empty()
        && name.len() <= 240
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '%'])
        && !name.chars().any(char::is_control)
        && if image {
            matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tif" | "tiff"
            )
        } else {
            matches!(
                ext.as_str(),
                "md" | "markdown" | "mdown" | "mkd" | "mdx" | "txt"
            )
        }
}
fn permitted_ip(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v) if v.is_private() || v.is_loopback())
}
fn lan_ip() -> String {
    // UDP connect selects a route; it sends no packets and performs no discovery.
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map(|a| a.ip())
        .ok()
        .filter(|ip| permitted_ip(*ip))
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
        .to_string()
}

fn private_dir(path: &Path) -> ApiResult<()> {
    fs::create_dir_all(path).map_err(storage)?;
    if fs::symlink_metadata(path)
        .map_err(storage)?
        .file_type()
        .is_symlink()
    {
        return Err(error("handoff_unsafe_storage"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(storage)?;
    }
    Ok(())
}
fn atomic(path: &Path, bytes: &[u8]) -> ApiResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| error("handoff_unsafe_storage"))?;
    private_dir(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(storage)?;
    temp.write_all(bytes).map_err(storage)?;
    temp.as_file().sync_all().map_err(storage)?;
    temp.persist(path).map_err(storage)?;
    #[cfg(unix)]
    {
        fs::File::open(parent)
            .and_then(|d| d.sync_all())
            .map_err(storage)?;
    }
    Ok(())
}
/// Immutable intent/received bytes: repair missing files, never overwrite unknown edits.
fn ensure_bytes(path: &Path, bytes: &[u8]) -> ApiResult<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            if observed_bytes(path, bytes.len().max(1)).ok().as_deref() != Some(bytes) {
                return Err(ApiError::new(409, "handoff_document_conflict"));
            }
            return Ok(());
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(storage(e)),
    }
    let parent = path
        .parent()
        .ok_or_else(|| error("handoff_unsafe_storage"))?;
    private_dir(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(storage)?;
    temp.write_all(bytes).map_err(storage)?;
    temp.as_file().sync_all().map_err(storage)?;
    if let Err(e) = temp.persist_noclobber(path) {
        if e.error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(storage(e));
        }
        if observed_bytes(path, bytes.len().max(1)).ok().as_deref() != Some(bytes) {
            return Err(ApiError::new(409, "handoff_document_conflict"));
        }
    }
    #[cfg(unix)]
    {
        fs::File::open(parent)
            .and_then(|d| d.sync_all())
            .map_err(storage)?;
    }
    if observed_bytes(path, bytes.len().max(1)).ok().as_deref() != Some(bytes) {
        return Err(ApiError::new(409, "handoff_document_conflict"));
    }
    Ok(())
}
fn write_json(path: &Path, value: &impl Serialize) -> ApiResult<()> {
    atomic(path, &serde_json::to_vec(value).map_err(storage)?)
}
fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> ApiResult<T> {
    let file = fs::File::open(path).map_err(storage)?;
    let meta = file.metadata().map_err(storage)?;
    if !meta.is_file() || meta.len() > (MAX_WIRE + MAX_CONTENT + 64 * 1024) as u64 {
        return Err(error("handoff_storage_invalid"));
    }
    serde_json::from_reader(file).map_err(storage)
}

struct Identity {
    key: Arc<rustls::sign::CertifiedKey>,
    public: Vec<u8>,
}
impl Identity {
    fn open(root: &Path) -> ApiResult<Self> {
        private_dir(root)?;
        let path = root.join("identity.pk8");
        if !path.exists() {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).map_err(|_| error("handoff_random"))?;
            let mut encoded = ED25519_PK8_PREFIX.to_vec();
            encoded.extend_from_slice(&seed);
            // RFC 8410 PKCS#8 encoding only; key derivation/signing stays in ring.
            let mut temp = tempfile::NamedTempFile::new_in(root).map_err(storage)?;
            temp.write_all(&encoded).map_err(storage)?;
            temp.as_file().sync_all().map_err(storage)?;
            if let Err(e) = temp.persist_noclobber(&path) {
                if e.error.kind() != std::io::ErrorKind::AlreadyExists {
                    return Err(storage(e));
                }
            }
            #[cfg(unix)]
            {
                fs::File::open(root)
                    .and_then(|d| d.sync_all())
                    .map_err(storage)?;
            }
            encoded.fill(0);
            seed.fill(0);
        }
        if fs::metadata(&path).map_err(storage)?.len() != 48 {
            return Err(error("handoff_identity_invalid"));
        }
        let mut encoded = fs::read(path).map_err(storage)?;
        if encoded.len() != 48 || !encoded.starts_with(ED25519_PK8_PREFIX) {
            encoded.fill(0);
            return Err(error("handoff_identity_invalid"));
        }
        let signing = rustls::crypto::ring::sign::any_supported_type(&PrivateKeyDer::Pkcs8(
            PrivatePkcs8KeyDer::from(encoded.clone()),
        ))
        .map_err(|_| error("handoff_identity_invalid"));
        encoded.fill(0);
        let signing = signing?;
        let public = signing
            .public_key()
            .ok_or_else(|| error("handoff_identity_invalid"))?
            .as_ref()
            .to_vec();
        check_public(&public).map_err(|_| error("handoff_identity_invalid"))?;
        Ok(Self {
            key: Arc::new(rustls::sign::CertifiedKey::new(
                vec![CertificateDer::from(public.clone())],
                signing,
            )),
            public,
        })
    }
}
fn check_public(key: &[u8]) -> Result<(), rustls::Error> {
    if key.len() == 44 && key.starts_with(ED25519_SPKI_PREFIX) {
        Ok(())
    } else {
        Err(rustls::Error::General(
            "handoff peer identity rejected".into(),
        ))
    }
}
#[derive(Debug)]
struct PinnedServer(Vec<u8>);
#[derive(Debug)]
struct PairedClient(Arc<Mutex<Option<Vec<u8>>>>);
fn verify_signature(
    message: &[u8],
    cert: &CertificateDer<'_>,
    dss: &DigitallySignedStruct,
) -> Result<HandshakeSignatureValid, rustls::Error> {
    if dss.scheme != SignatureScheme::ED25519 {
        return Err(rustls::Error::General(
            "handoff signature scheme rejected".into(),
        ));
    }
    rustls::crypto::verify_tls13_signature_with_raw_key(
        message,
        &SubjectPublicKeyInfoDer::from(cert.as_ref()),
        dss,
        &rustls::crypto::ring::default_provider().signature_verification_algorithms,
    )
}
impl ServerCertVerifier for PinnedServer {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        check_public(cert.as_ref())?;
        if !intermediates.is_empty() || cert.as_ref() != self.0 {
            return Err(rustls::Error::General(
                "handoff pinned identity mismatch".into(),
            ));
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3 required".into()))
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_signature(m, c, d)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}
impl ClientCertVerifier for PairedClient {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        cert: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        check_public(cert.as_ref())?;
        let pinned = self
            .0
            .lock()
            .map_err(|_| rustls::Error::General("handoff unavailable".into()))?;
        if !intermediates.is_empty()
            || pinned
                .as_ref()
                .is_some_and(|key| key.as_slice() != cert.as_ref())
        {
            return Err(rustls::Error::General(
                "handoff paired identity mismatch".into(),
            ));
        }
        // Initially only proof of key possession. No document is released until both explicit confirmations.
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3 required".into()))
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_signature(m, c, d)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}
fn client_config(identity: &Identity, peer: Vec<u8>) -> ApiResult<Arc<rustls::ClientConfig>> {
    check_public(&peer).map_err(network)?;
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .map_err(network)?
    .dangerous()
    .with_custom_certificate_verifier(Arc::new(PinnedServer(peer)))
    .with_client_cert_resolver(Arc::new(
        rustls::client::AlwaysResolvesClientRawPublicKeys::new(identity.key.clone()),
    ));
    config.alpn_protocols = vec![ALPN.to_vec()];
    config.resumption = rustls::client::Resumption::disabled();
    config.enable_early_data = false;
    Ok(Arc::new(config))
}
fn server_config(
    identity: &Identity,
    peer: Arc<Mutex<Option<Vec<u8>>>>,
) -> ApiResult<Arc<rustls::ServerConfig>> {
    let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .map_err(network)?
    .with_client_cert_verifier(Arc::new(PairedClient(peer)))
    .with_cert_resolver(Arc::new(
        rustls::server::AlwaysResolvesServerRawPublicKeys::new(identity.key.clone()),
    ));
    config.alpn_protocols = vec![ALPN.to_vec()];
    config.send_tls13_tickets = 0;
    config.max_early_data_size = 0;
    Ok(Arc::new(config))
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invitation {
    protocol: String,
    transfer_id: String,
    host: String,
    port: u16,
    sender_public_key: String,
    sender_fingerprint: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset {
    name: String,
    reference: String,
    sha256: String,
    data: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    transfer_id: String,
    name: String,
    content: String,
    base_revision: String,
    revision: String,
    assets: Vec<Asset>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Record {
    transfer_id: String,
    role: String,
    state: String,
    base_revision: String,
    peer_public_key: String,
    verification_code: String,
    #[serde(default)]
    pairing_attempt_id: String,
    #[serde(default)]
    pending_pairings: Vec<PairingAttempt>,
    local_confirmed: bool,
    peer_confirmed: bool,
    invitation: Invitation,
    error_code: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
struct PairingAttempt {
    pairing_attempt_id: String,
    verification_code: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct ReturnReceipt {
    return_id: String,
    receipt: String,
    persisted: bool,
    pending_review: bool,
}

struct Service {
    root: PathBuf,
    data_dir: PathBuf,
    identity: Identity,
    gate: Mutex<()>,
}
impl Service {
    fn open(data: &Path) -> ApiResult<Self> {
        private_dir(data)?;
        // iOS and macOS commonly provide /var aliases. Resolve the owned root
        // once, then retain strict no-follow reads beneath the canonical root.
        let canonical_data = fs::canonicalize(data).map_err(storage)?;
        let root = canonical_data.join("mobile-handoff");
        private_dir(&root)?;
        private_dir(&root.join("transfers"))?;
        Ok(Self {
            identity: Identity::open(&root)?,
            root,
            // Staging references are exact paths minted by the existing app;
            // retain its spelling for that module's strict reference checks.
            data_dir: data.into(),
            gate: Mutex::new(()),
        })
    }
    fn folder(&self, id: &str) -> ApiResult<PathBuf> {
        Ok(self.root.join("transfers").join(ident(id)?))
    }
    fn record(&self, id: &str) -> ApiResult<Record> {
        read_json(&self.folder(id)?.join("record.json"))
    }
    fn store(&self, r: &Record) -> ApiResult<()> {
        write_json(&self.folder(&r.transfer_id)?.join("record.json"), r)
    }
    fn update<T>(&self, id: &str, f: impl FnOnce(&mut Record) -> ApiResult<T>) -> ApiResult<T> {
        let _guard = self.gate.lock().map_err(storage)?;
        let mut record = self.record(id)?;
        let result = f(&mut record)?;
        self.store(&record)?;
        Ok(result)
    }
    fn status(&self, id: &str) -> ApiResult<Value> {
        let record = self.record(id)?;
        let folder = self.folder(id)?;
        let mut returns = Vec::new();
        if let Ok(entries) = fs::read_dir(folder.join("returns")) {
            for entry in entries.filter_map(Result::ok).take(128) {
                let name = entry.file_name().to_string_lossy().into_owned();
                if ident(&name).is_err() {
                    continue;
                }
                if let Ok(doc) = read_json::<Document>(&entry.path().join("document.json")) {
                    let complete = read_json::<ReturnReceipt>(&entry.path().join("receipt.json"))
                        .ok()
                        .is_some_and(|r| r.persisted && r.pending_review);
                    returns.push(json!({"return_id":name,"path":complete.then(||entry.path().join("working").join(&doc.name)),"base_revision":doc.base_revision,"revision":doc.revision,"pending_review":complete,"completion_pending":!complete}));
                }
            }
        }
        let doc = read_json::<Document>(&folder.join("received.json")).ok();
        let completed = read_json::<Value>(&folder.join("received-complete.json"))
            .ok()
            .is_some_and(|receipt| {
                receipt["persisted"] == true
                    && doc
                        .as_ref()
                        .is_some_and(|d| receipt["revision"] == d.revision)
            });
        let mut sends = Vec::new();
        if let Ok(entries) = fs::read_dir(folder.join("pending-returns")) {
            for entry in entries.filter_map(Result::ok).take(128) {
                let name = entry.file_name().to_string_lossy().into_owned();
                if ident(&name).is_err() {
                    continue;
                }
                sends.push(json!({"return_id":name,"path":entry.path().join("draft.md"),"acknowledged":entry.path().join("receipt.json").is_file(),"retained":true}));
            }
        }
        let state = if record.state == "stopped" || record.error_code.is_some() {
            record.state.as_str()
        } else if record.local_confirmed && record.peer_confirmed {
            if completed {
                "received"
            } else {
                "ready"
            }
        } else {
            record.state.as_str()
        };
        Ok(
            json!({"ok":true,"protocol":PROTOCOL,"transfer_id":id,"role":record.role,"state":state,
            "verification_code":record.verification_code,"identity_fingerprint":hash(&self.identity.public),
            "peer_fingerprint":if record.peer_public_key.is_empty(){String::new()}else{hash(&B64.decode(&record.peer_public_key).map_err(storage)?)},
            "local_confirmed":record.local_confirmed,"peer_confirmed":record.peer_confirmed,"error_code":record.error_code,
            "invitation":record.invitation,"document":doc.as_ref().filter(|_|completed).map(|d|json!({"path":folder.join("received").join(&d.name),"name":d.name,"base_revision":d.base_revision,"revision":d.revision})),
            "receive_pending":doc.is_some()&&!completed,"pending_returns":returns,"pending_sends":sends,"retained":true}),
        )
    }
    fn failed(&self, id: &str, code: &str) {
        let _ = self.update(id, |r| {
            r.error_code = Some(code.into());
            Ok(())
        });
    }
}

fn validate_document(doc: &Document, id: &str, base: &str) -> ApiResult<()> {
    if doc.schema != 1
        || doc.transfer_id != id
        || doc.base_revision != base
        || base.len() != 64
        || !base.bytes().all(|b| b.is_ascii_hexdigit())
        || !valid_name(&doc.name, false)
        || doc.content.len() > MAX_CONTENT
        || hash(doc.content.as_bytes()) != doc.revision
        || doc.assets.len() > 64
    {
        return Err(error("handoff_document_invalid"));
    }
    let mut total = 0usize;
    let mut refs = HashSet::new();
    for asset in &doc.assets {
        let expected = format!(
            "readmd-assets/{}",
            percent_encoding::utf8_percent_encode(&asset.name, percent_encoding::NON_ALPHANUMERIC)
        );
        if !valid_name(&asset.name, true)
            || asset.reference != expected
            || !refs.insert(asset.reference.as_str())
            || asset.data.len() > ((MAX_ASSET + 2) / 3) * 4
        {
            return Err(error("handoff_asset_invalid"));
        }
        let bytes = B64
            .decode(&asset.data)
            .map_err(|_| error("handoff_asset_invalid"))?;
        total = total.saturating_add(bytes.len());
        if bytes.len() > MAX_ASSET || total > MAX_ASSETS || hash(&bytes) != asset.sha256 {
            return Err(error("handoff_asset_invalid"));
        }
    }
    for (_, reference) in crate::document_assets::image_references(&doc.content) {
        if reference.starts_with("https://")
            || reference.starts_with("http://")
            || reference.starts_with("data:")
            || reference.starts_with('#')
        {
            continue;
        }
        if !refs.contains(reference.as_str()) {
            return Err(error("handoff_asset_missing"));
        }
    }
    if serde_json::to_vec(doc).map_err(storage)?.len() > MAX_WIRE - 4096 {
        return Err(error("handoff_size_limit"));
    }
    Ok(())
}
fn persist_document(folder: &Path, doc: &Document, allow_edited: bool) -> ApiResult<PathBuf> {
    validate_document(doc, &doc.transfer_id, &doc.base_revision)?;
    private_dir(folder)?;
    private_dir(&folder.join("readmd-assets"))?;
    for asset in &doc.assets {
        ensure_bytes(
            &folder.join("readmd-assets").join(&asset.name),
            &B64.decode(&asset.data).map_err(storage)?,
        )?;
    }
    let path = folder.join(&doc.name);
    if allow_edited && path.exists() {
        let _ = observed_bytes(&path, MAX_CONTENT)?;
    } else {
        ensure_bytes(&path, doc.content.as_bytes())?;
    }
    Ok(path)
}
fn observed_bytes(path: &Path, max: usize) -> ApiResult<Vec<u8>> {
    match crate::document_operations::observe(path, max as u64)
        .map_err(|_| error("handoff_asset_unavailable"))?
    {
        crate::document_operations::Observation::Regular(file) => Ok(file.bytes().to_vec()),
        _ => Err(error("handoff_asset_unavailable")),
    }
}
/// Explicit retry may replay only an already frozen intent beneath this
/// transfer. Never create a directory, recapture live resources, or decode via
/// the reader's encoding/normalization path. A surviving draft alone is not a
/// complete send intent: the immutable, validated document must also exist.
fn retained_return(folder: &Path, id: &str, original: &Document) -> ApiResult<Document> {
    if !folder.exists() {
        return Err(ApiError::new(404, "handoff_return_not_found"));
    }
    crate::document_operations::validate_directory(folder)
        .map_err(|_| ApiError::new(409, "handoff_return_unavailable"))?;
    let draft = observed_bytes(&folder.join("draft.md"), MAX_CONTENT)
        .map_err(|_| ApiError::new(409, "handoff_return_unavailable"))?;
    // UTF-8 validation retains BOMs, CRLFs and all source bytes; it performs no
    // stripping, replacement, or loadFile/open-document side effects.
    let _draft = String::from_utf8(draft).map_err(|_| error("handoff_return_invalid_utf8"))?;
    let bytes = observed_bytes(&folder.join("document.json"), MAX_WIRE)
        .map_err(|_| ApiError::new(409, "handoff_return_unavailable"))?;
    let document: Document =
        serde_json::from_slice(&bytes).map_err(|_| error("handoff_document_invalid"))?;
    validate_document(&document, id, &original.base_revision)?;
    if document.name != original.name {
        return Err(error("handoff_document_invalid"));
    }
    Ok(document)
}
fn capture(
    service: &Service,
    app: &App,
    id: &str,
    name: &str,
    content: &str,
    base_revision: &str,
    base_dir: &Path,
    folder: &Path,
) -> ApiResult<Document> {
    if content.len() > MAX_CONTENT || !valid_name(name, false) {
        return Err(error("handoff_size_limit"));
    }
    if crate::document_assets::image_references(content).len() > 64 {
        return Err(error("handoff_size_limit"));
    }
    private_dir(folder)?;
    let base = fs::canonicalize(base_dir).map_err(storage)?;
    let mut handles = crate::document_assets::discover_staged(content, &service.data_dir)
        .map_err(|_| error("handoff_asset_unavailable"))?;
    let staged: HashSet<_> = handles.iter().map(|a| a.reference.clone()).collect();
    handles.extend(
        crate::document_assets::local_handles(content, &base)
            .into_iter()
            .filter(|a| !staged.contains(&a.reference)),
    );
    if handles.len() > 64 {
        return Err(error("handoff_size_limit"));
    }
    private_dir(&folder.join("snapshot-sources"))?;
    let mut copied = Vec::new();
    let mut total = 0usize;
    for (index, handle) in handles.iter().enumerate() {
        let path = Path::new(&handle.path);
        let canonical = fs::canonicalize(path).map_err(|_| error("handoff_asset_unavailable"))?;
        if !valid_name(&handle.name, true)
            || (!staged.contains(&handle.reference) && !canonical.starts_with(&base))
        {
            return Err(error("handoff_asset_outside_document"));
        }
        // A document's parent is NOT an authorization root. Use already-authorized
        // workspace roots, this transfer's received files, or validated app staging.
        if !staged.contains(&handle.reference)
            && !canonical.starts_with(service.folder(id)?.join("received"))
            && app.paths.check_doc_allowed(&canonical).is_err()
        {
            return Err(ApiError::new(403, "handoff_asset_not_authorized"));
        }
        let bytes = observed_bytes(&canonical, MAX_ASSET)?;
        if staged.contains(&handle.reference)
            && path.file_stem().and_then(|s| s.to_str()) != Some(hash(&bytes).as_str())
        {
            return Err(error("handoff_asset_unavailable"));
        }
        total = total.saturating_add(bytes.len());
        if total > MAX_ASSETS {
            return Err(error("handoff_size_limit"));
        }
        let dest = folder.join("snapshot-sources").join(format!(
            "{index}.{}",
            Path::new(&handle.name)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("png")
        ));
        ensure_bytes(&dest, &bytes)?;
        copied.push(crate::document_assets::AssetHandle {
            path: dest.to_string_lossy().into_owned(),
            name: handle.name.clone(),
            reference: handle.reference.clone(),
        });
        write_json(
            &folder.join("snapshot-sources").join("manifest.json"),
            &copied,
        )?;
    }
    let target = folder.join(name);
    let mut material = crate::document_assets::materialize(content, &target, &copied)
        .map_err(|_| error("handoff_asset_unavailable"))?;
    let assets = material
        .assets
        .iter()
        .map(|a| {
            let bytes = observed_bytes(Path::new(&a.path), MAX_ASSET)?;
            Ok(Asset {
                name: a.name.clone(),
                reference: a.reference.clone(),
                sha256: hash(&bytes),
                data: B64.encode(bytes),
            })
        })
        .collect::<ApiResult<Vec<_>>>()?;
    let doc = Document {
        schema: 1,
        transfer_id: id.into(),
        name: name.into(),
        content: material.text.clone(),
        base_revision: base_revision.into(),
        revision: hash(material.text.as_bytes()),
        assets,
    };
    validate_document(&doc, id, base_revision)?;
    ensure_bytes(&target, doc.content.as_bytes())?;
    material.commit();
    Ok(doc)
}

#[derive(Default)]
pub struct Runtime {
    service: Mutex<Option<Arc<Service>>>,
    hosts: Mutex<HashMap<String, Host>>,
}
struct Host {
    stop: Arc<AtomicBool>,
}
impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Runtime {
    fn service(&self, app: &App) -> ApiResult<Arc<Service>> {
        let mut held = self.service.lock().map_err(storage)?;
        if held.is_none() {
            *held = Some(Arc::new(Service::open(&app.paths.data_dir)?));
        }
        Ok(held.as_ref().unwrap().clone())
    }
    fn listen(&self, service: Arc<Service>, id: &str, bind: &str) -> ApiResult<()> {
        let ip: IpAddr = bind.parse().map_err(|_| error("handoff_address_invalid"))?;
        if !permitted_ip(ip) {
            return Err(error("handoff_address_invalid"));
        }
        let mut hosts = self.hosts.lock().map_err(storage)?;
        if hosts.contains_key(id) {
            return Ok(());
        }
        if hosts.len() >= 4 {
            return Err(ApiError::new(409, "handoff_busy"));
        }
        let record = service.record(id)?;
        if record.role != "sender" || !service.folder(id)?.join("outgoing.json").is_file() {
            return Err(error("handoff_not_sender"));
        }
        let peer = if record.peer_public_key.is_empty() {
            None
        } else {
            Some(B64.decode(&record.peer_public_key).map_err(storage)?)
        };
        let pinned = Arc::new(Mutex::new(peer));
        let config = server_config(&service.identity, pinned.clone())?;
        let listener = TcpListener::bind(SocketAddr::new(ip, 0)).map_err(network)?;
        let port = listener.local_addr().map_err(network)?.port();
        listener.set_nonblocking(true).map_err(network)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let transfer = id.to_string();
        service.update(id, |r| {
            r.invitation.host = bind.into();
            r.invitation.port = port;
            r.state = if r.peer_public_key.is_empty() {
                "waiting_peer"
            } else {
                "awaiting_confirmation"
            }
            .into();
            r.error_code = None;
            Ok(())
        })?;
        std::thread::Builder::new()
            .name("readmd-handoff-listen".into())
            .spawn(move || {
                let active = Arc::new(AtomicUsize::new(0));
                while !stopped.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, peer_addr)) => {
                            if !permitted_ip(peer_addr.ip()) {
                                continue;
                            }
                            if active.fetch_add(1, Ordering::AcqRel) >= 4 {
                                active.fetch_sub(1, Ordering::AcqRel);
                                continue;
                            }
                            if stream.set_nonblocking(false).is_err() {
                                active.fetch_sub(1, Ordering::AcqRel);
                                continue;
                            }
                            let service = service.clone();
                            let config = config.clone();
                            let transfer = transfer.clone();
                            let pinned = pinned.clone();
                            let active = active.clone();
                            let stopped = stopped.clone();
                            let running = active.clone();
                            if std::thread::Builder::new()
                                .name("readmd-handoff-peer".into())
                                .spawn(move || {
                                    let _ = serve_peer(
                                        stream, &service, &transfer, config, pinned, &stopped,
                                    );
                                    active.fetch_sub(1, Ordering::AcqRel);
                                })
                                .is_err()
                            {
                                running.fetch_sub(1, Ordering::AcqRel);
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(30))
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(network)?;
        hosts.insert(id.into(), Host { stop });
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRequest {
    route: String,
    transfer_id: String,
    payload: Value,
}
fn write_frame(out: &mut impl Write, value: &impl Serialize) -> ApiResult<()> {
    let data = serde_json::to_vec(value).map_err(storage)?;
    if data.len() > MAX_WIRE {
        return Err(error("handoff_size_limit"));
    }
    out.write_all(&(data.len() as u32).to_be_bytes())
        .and_then(|_| out.write_all(&data))
        .and_then(|_| out.flush())
        .map_err(network)
}
fn read_frame<T: for<'de> Deserialize<'de>>(input: &mut impl Read, max: usize) -> ApiResult<T> {
    let mut size = [0u8; 4];
    input.read_exact(&mut size).map_err(network)?;
    let size = u32::from_be_bytes(size) as usize;
    if size == 0 || size > max {
        return Err(error("handoff_size_limit"));
    }
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes).map_err(network)?;
    serde_json::from_slice(&bytes).map_err(|_| error("handoff_protocol_invalid"))
}
fn export_context(id: &str, sender: &[u8], receiver: &[u8]) -> Vec<u8> {
    let mut context = PROTOCOL.as_bytes().to_vec();
    context.extend_from_slice(id.as_bytes());
    context.extend_from_slice(sender);
    context.extend_from_slice(receiver);
    context
}
fn code(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        .as_bytes()
        .chunks(4)
        .map(|g| std::str::from_utf8(g).unwrap())
        .collect::<Vec<_>>()
        .join("-")
}
fn serve_peer(
    stream: TcpStream,
    service: &Service,
    id: &str,
    config: Arc<rustls::ServerConfig>,
    pinned: Arc<Mutex<Option<Vec<u8>>>>,
    stop: &AtomicBool,
) -> ApiResult<()> {
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .map_err(network)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(8)))
        .map_err(network)?;
    let mut tls = rustls::StreamOwned::new(
        rustls::ServerConnection::new(config).map_err(network)?,
        stream,
    );
    while tls.conn.is_handshaking() {
        tls.conn.complete_io(&mut tls.sock).map_err(network)?;
    }
    if tls.conn.alpn_protocol() != Some(ALPN) || stop.load(Ordering::Acquire) {
        return Err(error("handoff_protocol_invalid"));
    }
    let peer = tls
        .conn
        .peer_certificates()
        .and_then(|c| c.first())
        .ok_or_else(|| error("handoff_identity_invalid"))?
        .as_ref()
        .to_vec();
    let mut exported = [0u8; 12];
    tls.conn
        .export_keying_material(
            &mut exported,
            b"EXPORTER-ReadMD-Handoff-Verification-v1",
            Some(&export_context(id, &service.identity.public, &peer)),
        )
        .map_err(network)?;
    let request: WireRequest = read_frame(
        &mut tls,
        if service.record(id)?.local_confirmed {
            MAX_WIRE
        } else {
            16 * 1024
        },
    )?;
    let result = network_request(service, id, &peer, &code(&exported), request, &pinned, stop);
    let response = match result {
        Ok(value) => value,
        Err(e) => json!({"ok":false,"error_code":e.code}),
    };
    write_frame(&mut tls, &response)?;
    tls.conn.send_close_notify();
    let _ = tls.flush();
    Ok(())
}
fn network_request(
    service: &Service,
    id: &str,
    peer: &[u8],
    verification: &str,
    request: WireRequest,
    pinned: &Mutex<Option<Vec<u8>>>,
    stop: &AtomicBool,
) -> ApiResult<Value> {
    if request.transfer_id != id || stop.load(Ordering::Acquire) {
        return Err(error("handoff_not_found"));
    }
    let _guard = service.gate.lock().map_err(storage)?;
    let mut record = service.record(id)?;
    if record.state == "stopped" || record.role != "sender" {
        return Err(error("handoff_stopped"));
    }
    let peer_encoded = B64.encode(peer);
    if request.route == "/pair" {
        if !request
            .payload
            .as_object()
            .is_some_and(|o| o.len() == 1 && o.contains_key("pairing_attempt_id"))
        {
            return Err(error("handoff_protocol_invalid"));
        }
        let attempt = ident(text(&request.payload, "pairing_attempt_id")?)?;
        if record.peer_public_key.is_empty() {
            record.peer_public_key = peer_encoded;
            record.verification_code = verification.into();
            record.pairing_attempt_id = attempt.into();
            record.state = "awaiting_confirmation".into();
            record.error_code = None;
            service.store(&record)?;
        } else if record.peer_public_key != peer_encoded {
            return Err(ApiError::new(403, "handoff_identity_invalid"));
        }
        // The first durable binding wins. A retry by the same proven TLS key
        // receives that exact receipt, never a newly derived comparison code.
        // This also handles a response lost after commit and in-flight retries.
        *pinned.lock().map_err(storage)? = Some(peer.to_vec());
        return Ok(
            json!({"ok":true,"pairing_attempt_id":record.pairing_attempt_id,"verification_code":record.verification_code,
                "local_confirmed":record.local_confirmed,"peer_confirmed":record.peer_confirmed}),
        );
    }
    if record.peer_public_key != peer_encoded {
        return Err(ApiError::new(403, "handoff_identity_invalid"));
    }
    if request.route == "/confirm" {
        if text(&request.payload, "verification_code")? != record.verification_code
            || text(&request.payload, "peer_fingerprint")? != hash(&service.identity.public)
        {
            return Err(error("handoff_confirmation_mismatch"));
        }
        record.peer_confirmed = true;
        record.error_code = None;
        service.store(&record)?;
    }
    if request.route == "/status" || request.route == "/confirm" {
        return Ok(
            json!({"ok":true,"local_confirmed":record.local_confirmed,"peer_confirmed":record.peer_confirmed}),
        );
    }
    if !record.local_confirmed || !record.peer_confirmed {
        return Err(ApiError::new(409, "handoff_confirmation_required"));
    }
    match request.route.as_str() {
        "/document" => {
            let doc: Document = read_json(&service.folder(id)?.join("outgoing.json"))?;
            validate_document(&doc, id, &record.base_revision)?;
            Ok(json!({"ok":true,"document":doc}))
        }
        "/return" => {
            let return_id = ident(text(&request.payload, "return_id")?)?;
            let doc: Document = serde_json::from_value(request.payload["document"].clone())
                .map_err(|_| error("handoff_document_invalid"))?;
            validate_document(&doc, id, &record.base_revision)?;
            let returns = service.folder(id)?.join("returns");
            private_dir(&returns)?;
            let folder = returns.join(return_id);
            if !folder.exists() && fs::read_dir(&returns).map_err(storage)?.count() >= 128 {
                return Err(error("handoff_return_limit"));
            }
            private_dir(&folder)?;
            let serialized = serde_json::to_vec(&doc).map_err(storage)?;
            let receipt = hash(&serialized);
            if folder.join("document.json").exists() {
                let previous: Document = read_json(&folder.join("document.json"))?;
                if hash(&serde_json::to_vec(&previous).map_err(storage)?) != receipt {
                    return Err(ApiError::new(409, "handoff_return_conflict"));
                }
            } else {
                ensure_bytes(&folder.join("document.json"), &serialized)?;
            }
            if folder.join("receipt.json").is_file() {
                let prior: ReturnReceipt = read_json(&folder.join("receipt.json"))?;
                if prior.return_id != return_id
                    || prior.receipt != receipt
                    || !prior.persisted
                    || !prior.pending_review
                {
                    return Err(error("handoff_receipt_invalid"));
                }
                return Ok(json!({"ok":true,"receipt":prior}));
            }
            persist_document(&folder.join("working"), &doc, false)?;
            let receipt = ReturnReceipt {
                return_id: return_id.into(),
                receipt,
                persisted: true,
                pending_review: true,
            };
            write_json(&folder.join("receipt.json"), &receipt)?;
            Ok(json!({"ok":true,"receipt":receipt}))
        }
        _ => Err(ApiError::new(404, "handoff_not_found")),
    }
}

fn exchange(
    service: &Service,
    record: &Record,
    route: &str,
    mut payload: Value,
) -> ApiResult<Value> {
    let invitation = &record.invitation;
    let ip: IpAddr = invitation
        .host
        .parse()
        .map_err(|_| error("handoff_address_invalid"))?;
    if !permitted_ip(ip) || invitation.port < 1024 {
        return Err(error("handoff_address_invalid"));
    }
    let public = B64
        .decode(&invitation.sender_public_key)
        .map_err(|_| error("handoff_identity_invalid"))?;
    if hash(&public) != invitation.sender_fingerprint {
        return Err(error("handoff_identity_invalid"));
    }
    let stream = TcpStream::connect_timeout(
        &SocketAddr::new(ip, invitation.port),
        Duration::from_secs(5),
    )
    .map_err(network)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .map_err(network)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(8)))
        .map_err(network)?;
    let config = client_config(&service.identity, public.clone())?;
    let conn = rustls::ClientConnection::new(
        config,
        ServerName::try_from("readmd-handoff.invalid")
            .map_err(network)?
            .to_owned(),
    )
    .map_err(network)?;
    let mut tls = rustls::StreamOwned::new(conn, stream);
    while tls.conn.is_handshaking() {
        tls.conn.complete_io(&mut tls.sock).map_err(network)?;
    }
    if tls.conn.alpn_protocol() != Some(ALPN) {
        return Err(error("handoff_protocol_invalid"));
    }
    if route == "/pair" {
        let mut exported = [0u8; 12];
        tls.conn
            .export_keying_material(
                &mut exported,
                b"EXPORTER-ReadMD-Handoff-Verification-v1",
                Some(&export_context(
                    &record.transfer_id,
                    &public,
                    &service.identity.public,
                )),
            )
            .map_err(network)?;
        let attempt = PairingAttempt {
            pairing_attempt_id: uuid::Uuid::new_v4().to_string(),
            verification_code: code(&exported),
        };
        // Retain every unacknowledged channel binding before sending. An older
        // request may still commit after a retry begins. Do not replace the
        // visible/confirmed code until a receipt selects a locally known attempt.
        service.update(&record.transfer_id, |r| {
            if r.pending_pairings.len() >= MAX_PENDING_PAIRINGS {
                return Err(ApiError::new(409, "handoff_pairing_retry_limit"));
            }
            r.pending_pairings.push(attempt.clone());
            Ok(())
        })?;
        payload = json!({"pairing_attempt_id":attempt.pairing_attempt_id});
    }
    write_frame(
        &mut tls,
        &WireRequest {
            route: route.into(),
            transfer_id: record.transfer_id.clone(),
            payload,
        },
    )?;
    let response: Value = read_frame(&mut tls, MAX_WIRE)?;
    if response["ok"] != true {
        let code = response["error_code"]
            .as_str()
            .filter(|s| s.len() <= 64 && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
            .unwrap_or("handoff_network_or_identity");
        return Err(ApiError::new(409, code));
    }
    if route == "/pair" {
        let selected = text(&response, "pairing_attempt_id")?;
        let verification = text(&response, "verification_code")?;
        let remote_confirmed = response["local_confirmed"]
            .as_bool()
            .ok_or_else(|| error("handoff_protocol_invalid"))?;
        let _ = response["peer_confirmed"]
            .as_bool()
            .ok_or_else(|| error("handoff_protocol_invalid"))?;
        service.update(&record.transfer_id, |r| {
            let known = r
                .pending_pairings
                .iter()
                .find(|attempt| {
                    attempt.pairing_attempt_id == selected
                        && attempt.verification_code == verification
                })
                .cloned();
            // Existing pre-journal records persisted their original exporter
            // code before sending. Recover only an exact match to that known
            // code, not an arbitrary code supplied by the remote endpoint.
            let legacy = selected.is_empty()
                && record.pairing_attempt_id.is_empty()
                && !record.verification_code.is_empty()
                && record.verification_code == verification;
            if known.is_none() && !legacy
                || r.local_confirmed
                    && !r.verification_code.is_empty()
                    && r.verification_code != verification
            {
                return Err(error("handoff_confirmation_mismatch"));
            }
            r.verification_code = verification.into();
            r.pairing_attempt_id = selected.into();
            // Once the immutable sender receipt is known, all other candidates
            // are provably unused. Keep the chosen binding for restart/replay.
            r.pending_pairings = known.into_iter().collect();
            r.peer_confirmed = remote_confirmed;
            r.error_code = None;
            Ok(())
        })?;
    }
    tls.conn.send_close_notify();
    let _ = tls.flush();
    Ok(response)
}
fn refresh(service: &Service, id: &str) -> ApiResult<Record> {
    let record = service.record(id)?;
    if record.role == "receiver"
        && record.state != "stopped"
        && !record.verification_code.is_empty()
    {
        let remote = exchange(service, &record, "/status", json!({}))?;
        let confirmed = remote["local_confirmed"]
            .as_bool()
            .ok_or_else(|| error("handoff_protocol_invalid"))?;
        service.update(id, |r| {
            r.peer_confirmed = confirmed;
            r.error_code = None;
            Ok(())
        })?;
    }
    service.record(id)
}

/// Local app-token/Origin protected control surface. The TLS listener never dispatches here.
pub fn endpoint(app: &Arc<App>, request: &Request) -> ApiResult<Response> {
    if request.method != "POST" {
        return Err(ApiError::new(405, "method_not_allowed"));
    }
    if !crate::server::app_token_authorized(app, request) {
        return Err(ApiError::new(403, "forbidden"));
    }
    let body = request.json()?;
    let action = text(&body, "action")?;
    let service = app.mobile_handoff.service(app)?;
    let result = (|| -> ApiResult<Value> {
        match action {
            "info" => Ok(
                json!({"ok":true,"protocol":PROTOCOL,"local_ipv4":lan_ip(),"identity_fingerprint":hash(&service.identity.public),"retained_return_retry":true}),
            ),
            "create" => {
                let raw = text(&body, "path")?;
                let content = text(&body, "content")?;
                let expected = text(&body, "base_revision")?;
                if content.len() > MAX_CONTENT {
                    return Err(error("handoff_size_limit"));
                }
                let (path, base) = crate::server::handoff_source(app, raw, expected)?;
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| error("handoff_document_type"))?;
                if !valid_name(name, false) {
                    return Err(error("handoff_document_type"));
                }
                let id = uuid::Uuid::new_v4().to_string();
                let folder = service.folder(&id)?;
                private_dir(&folder)?;
                atomic(&folder.join("draft.md"), content.as_bytes())?;
                write_json(
                    &folder.join("source.json"),
                    &json!({"path":path,"base_content":base,"base_revision":expected}),
                )?;
                let record = Record {
                    transfer_id: id.clone(),
                    role: "sender".into(),
                    state: "preparing".into(),
                    base_revision: expected.into(),
                    peer_public_key: String::new(),
                    verification_code: String::new(),
                    pairing_attempt_id: String::new(),
                    pending_pairings: Vec::new(),
                    local_confirmed: false,
                    peer_confirmed: false,
                    error_code: None,
                    invitation: Invitation {
                        protocol: PROTOCOL.into(),
                        transfer_id: id.clone(),
                        host: String::new(),
                        port: 0,
                        sender_public_key: B64.encode(&service.identity.public),
                        sender_fingerprint: hash(&service.identity.public),
                    },
                };
                service.store(&record)?;
                let prepared = (|| {
                    let doc = capture(
                        &service,
                        app,
                        &id,
                        name,
                        content,
                        expected,
                        path.parent()
                            .ok_or_else(|| error("handoff_document_type"))?,
                        &folder.join("outgoing"),
                    )?;
                    write_json(&folder.join("outgoing.json"), &doc)?;
                    let bind = body["bind_ip"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(lan_ip);
                    app.mobile_handoff.listen(service.clone(), &id, &bind)?;
                    service.status(&id)
                })();
                if let Err(ref failure) = prepared {
                    service.failed(&id, &failure.code);
                }
                prepared.map_err(|e| e.noted("transfer_id", id))
            }
            "join" => {
                let invitation: Invitation = serde_json::from_value(body["invitation"].clone())
                    .map_err(|_| error("handoff_invitation_invalid"))?;
                ident(&invitation.transfer_id)?;
                if invitation.protocol != PROTOCOL
                    || invitation.host.len() > 64
                    || invitation.sender_public_key.len() > 128
                {
                    return Err(error("handoff_invitation_invalid"));
                }
                let public = B64
                    .decode(&invitation.sender_public_key)
                    .map_err(|_| error("handoff_invitation_invalid"))?;
                check_public(&public).map_err(network)?;
                if hash(&public) != invitation.sender_fingerprint
                    || public == service.identity.public
                {
                    return Err(error("handoff_invitation_invalid"));
                }
                let id = invitation.transfer_id.clone();
                if service.folder(&id)?.join("record.json").exists() {
                    let previous = service.record(&id)?;
                    if previous.role != "receiver"
                        || previous.peer_public_key != invitation.sender_public_key
                    {
                        return Err(ApiError::new(409, "handoff_identity_invalid"));
                    }
                    service.update(&id, |r| {
                        r.invitation = invitation;
                        r.state = "awaiting_confirmation".into();
                        Ok(())
                    })?;
                } else {
                    service.store(&Record {
                        transfer_id: id.clone(),
                        role: "receiver".into(),
                        state: "connecting".into(),
                        base_revision: String::new(),
                        peer_public_key: invitation.sender_public_key.clone(),
                        verification_code: String::new(),
                        pairing_attempt_id: String::new(),
                        pending_pairings: Vec::new(),
                        local_confirmed: false,
                        peer_confirmed: false,
                        invitation,
                        error_code: None,
                    })?;
                }
                let record = service.record(&id)?;
                // /pair itself is idempotent for this fixed mutual-TLS identity.
                // A nonempty local code is only an intent, not proof of remote commit.
                let response = exchange(&service, &record, "/pair", json!({}));
                match response {
                    Ok(remote) => {
                        service.update(&id, |r| {
                            r.state = "awaiting_confirmation".into();
                            r.peer_confirmed = remote["local_confirmed"].as_bool().unwrap_or(false);
                            r.error_code = None;
                            Ok(())
                        })?;
                        service.status(&id)
                    }
                    Err(e) => {
                        service.failed(&id, &e.code);
                        Err(e.noted("transfer_id", id))
                    }
                }
            }
            "status" => {
                if let Some(id) = body["transfer_id"].as_str() {
                    // Status can refresh confirmation flags, but never fetches a document or draft.
                    if let Err(e) = refresh(&service, id) {
                        service.failed(id, &e.code);
                    }
                    let mut status = service.status(id)?;
                    status["listening"] = json!(app
                        .mobile_handoff
                        .hosts
                        .lock()
                        .map_err(storage)?
                        .contains_key(id));
                    Ok(status)
                } else {
                    let mut rows = Vec::new();
                    for entry in fs::read_dir(service.root.join("transfers"))
                        .map_err(storage)?
                        .filter_map(Result::ok)
                        .take(128)
                    {
                        if let Some(id) = entry.file_name().to_str().filter(|id| ident(id).is_ok())
                        {
                            if let Ok(row) = service.status(id) {
                                rows.push(row);
                            }
                        }
                    }
                    Ok(json!({"ok":true,"transfers":rows}))
                }
            }
            "confirm" => {
                let id = text(&body, "transfer_id")?;
                let peer = text(&body, "peer_fingerprint")?;
                let verification = text(&body, "verification_code")?;
                service.update(id, |r| {
                    if r.state == "stopped"
                        || r.verification_code.is_empty()
                        || r.verification_code != verification
                        || hash(&B64.decode(&r.peer_public_key).map_err(storage)?) != peer
                    {
                        return Err(error("handoff_confirmation_mismatch"));
                    }
                    r.local_confirmed = true;
                    r.error_code = None;
                    Ok(())
                })?;
                let record = service.record(id)?;
                if record.role == "receiver" {
                    let remote = exchange(
                        &service,
                        &record,
                        "/confirm",
                        json!({"verification_code":verification,"peer_fingerprint":peer}),
                    )?;
                    service.update(id, |r| {
                        r.peer_confirmed = remote["local_confirmed"]
                            .as_bool()
                            .ok_or_else(|| error("handoff_protocol_invalid"))?;
                        Ok(())
                    })?;
                }
                service.status(id)
            }
            "receive" => {
                let id = text(&body, "transfer_id")?;
                let record = refresh(&service, id)?;
                if record.role != "receiver"
                    || record.state == "stopped"
                    || !record.local_confirmed
                    || !record.peer_confirmed
                {
                    return Err(ApiError::new(409, "handoff_confirmation_required"));
                }
                let received = exchange(&service, &record, "/document", json!({}))?;
                let doc: Document = serde_json::from_value(received["document"].clone())
                    .map_err(|_| error("handoff_document_invalid"))?;
                validate_document(&doc, id, &doc.base_revision)?;
                let folder = service.folder(id)?;
                // Keep any edited received working copy. Re-fetching never overwrites it.
                let completed = read_json::<Value>(&folder.join("received-complete.json"))
                    .ok()
                    .is_some_and(|r| r["persisted"] == true && r["revision"] == doc.revision);
                if folder.join("received.json").exists() {
                    let old: Document = read_json(&folder.join("received.json"))?;
                    if old.revision != doc.revision {
                        return Err(ApiError::new(409, "handoff_document_conflict"));
                    }
                } else {
                    ensure_bytes(
                        &folder.join("received.json"),
                        &serde_json::to_vec(&doc).map_err(storage)?,
                    )?;
                }
                persist_document(&folder.join("received"), &doc, completed)?;
                if !completed {
                    write_json(
                        &folder.join("received-complete.json"),
                        &json!({"persisted":true,"revision":doc.revision}),
                    )?;
                }
                service.update(id, |r| {
                    r.base_revision = doc.base_revision.clone();
                    r.state = "received".into();
                    r.error_code = None;
                    Ok(())
                })?;
                service.status(id)
            }
            "return" => {
                let id = text(&body, "transfer_id")?;
                let record = service.record(id)?;
                let content = match body.get("content") {
                    None => None,
                    Some(Value::String(value)) if value.len() <= MAX_CONTENT => {
                        Some(value.as_str())
                    }
                    Some(Value::String(_)) => return Err(error("handoff_size_limit")),
                    Some(_) => return Err(error("handoff_invalid")),
                };
                if record.role != "receiver"
                    || record.state == "stopped"
                    || !record.local_confirmed
                    || !record.peer_confirmed
                {
                    return Err(ApiError::new(409, "handoff_confirmation_required"));
                }
                let return_id = match body.get("return_id") {
                    Some(Value::String(value)) => value.clone(),
                    None if content.is_some() => uuid::Uuid::new_v4().to_string(),
                    _ => return Err(error("handoff_invalid_id")),
                };
                ident(&return_id)?;
                let original: Document = read_json(&service.folder(id)?.join("received.json"))?;
                let folder = service.folder(id)?.join("pending-returns").join(&return_id);
                let doc = if let Some(content) = content {
                    private_dir(&folder)?;
                    ensure_bytes(&folder.join("draft.md"), content.as_bytes())?;
                    if folder.join("document.json").exists() {
                        let old: Document = read_json(&folder.join("document.json"))?;
                        validate_document(&old, id, &original.base_revision)?;
                        old
                    } else {
                        let doc = capture(
                            &service,
                            app,
                            id,
                            &original.name,
                            content,
                            &original.base_revision,
                            &service.folder(id)?.join("received"),
                            &folder.join("working"),
                        )?;
                        write_json(&folder.join("document.json"), &doc)?;
                        doc
                    }
                } else {
                    retained_return(&folder, id, &original)?
                };
                let expected = hash(&serde_json::to_vec(&doc).map_err(storage)?);
                let response = exchange(
                    &service,
                    &record,
                    "/return",
                    json!({"return_id":return_id,"document":doc}),
                )
                .map_err(|e| e.noted("return_id", return_id.clone()))?;
                let receipt: ReturnReceipt = serde_json::from_value(response["receipt"].clone())
                    .map_err(|_| error("handoff_receipt_invalid"))?;
                if receipt.return_id != return_id
                    || receipt.receipt != expected
                    || !receipt.persisted
                    || !receipt.pending_review
                {
                    return Err(error("handoff_receipt_invalid"));
                }
                write_json(&folder.join("receipt.json"), &receipt)?;
                Ok(json!({"ok":true,"transfer_id":id,"receipt":receipt,"retained":true}))
            }
            "resume" => {
                let id = text(&body, "transfer_id")?;
                let bind = body["bind_ip"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(lan_ip);
                app.mobile_handoff.listen(service.clone(), id, &bind)?;
                service.status(id)
            }
            "stop" => {
                let id = text(&body, "transfer_id")?;
                service.update(id, |r| {
                    r.state = "stopped".into();
                    Ok(())
                })?;
                app.mobile_handoff.hosts.lock().map_err(storage)?.remove(id);
                service.status(id)
            }
            _ => Err(ApiError::new(404, "handoff_not_found")),
        }
    })();
    result.map(|value| Response::json(&value).header("Cache-Control", "no-store"))
}
