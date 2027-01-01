//! Secret Service (libsecret-compatible) [`SecretStore`] for Linux, ported
//! from the Kotlin original (`LinuxSecretServiceStore` in
//! `PlatformSettings.desktop.kt`, backed by `LinuxSecretServiceWriter.kt`).
//!
//! Ported semantics of the original:
//!
//! * **One keyring item for the whole store.** All secrets live in a single
//!   Secret Service item with fixed attributes (the original's
//!   `LinuxSecretServiceStore.attributes`, see [`item_attributes`]):
//!   `service=com.metrolist.desktop`, `schema=metrolist-settings`,
//!   `account=desktop-secrets` (portable copies use
//!   `desktop-secrets-portable-<id>`, see [`portable_account`]), label
//!   [`ITEM_LABEL`]. Existing items created by the Kotlin original are
//!   found and rewritten unchanged.
//! * **Payload encoding.** The item's secret is the `java.util.Properties`
//!   serialization of all key/value pairs (via [`crate::properties`], so
//!   payloads written by the original stay readable), stored as one Base64
//!   line with the [`PAYLOAD_PREFIX`] prefix — a 1:1 port of
//!   `encodeLinuxCredentialPayload`/`decodeLinuxCredentialPayload`
//!   ([`encode_payload`]/[`decode_payload`]). Stored values *without* the
//!   prefix are read as plain properties text, like the original. An empty
//!   store is persisted with the original's [`CLEAR_KEY`] marker, which is
//!   stripped again on load.
//! * **Record selection.** When several items match the attributes, the
//!   readable and decodable record *with values* wins, then the newest
//!   modification time, then the object path — a port of the original's
//!   `selectLinuxCredentialRecord`.
//! * **Buffering.** Like [`crate::secret_store::FileSecretStore`], `put`/
//!   `remove` only change the in-memory state; [`SecretStore::flush`]
//!   persists the whole payload to the Secret Service (updating the item
//!   selected at open, or creating it in the default collection).
//!   [`SecretStore::keys`] is sorted ascending (`BTreeMap` order).
//!
//! The async `secret-service` crate (zbus-based) is used through its
//! `blocking` module, which wraps zbus' blocking connection — no own
//! executor or `block_on` is needed, keeping the dependency footprint at
//! the single `secret-service` crate. It must be compiled with the
//! `rt-async-io-crypto-rust` feature (zbus on async-io plus pure-Rust
//! DH/AES crypto, no OpenSSL system dependency), e.g.:
//!
//! ```toml
//! [target.'cfg(target_os = "linux")'.dependencies]
//! secret-service = { version = "4", default-features = false, features = ["rt-async-io-crypto-rust"] }
//! ```
//!
//! Documented deviations from the original:
//!
//! * The original's interactive keyring-unlock prompt state machine
//!   (`LinuxKeyringPrompts`, `LinuxCredentialSelection.Unlock`) is not
//!   ported: when items match the attributes but none can be read or
//!   decoded, [`SecretServiceStore::connect`] fails with a
//!   [`SecretStoreError`] so the caller can fall back to another store
//!   instead of overwriting unreadable secrets.
//! * The original journals pending changes to a legacy properties file and
//!   recovers them on the next start (`LinuxSecretServiceStore.recover`);
//!   this port persists only on [`SecretStore::flush`], like
//!   [`crate::secret_store::FileSecretStore`]. Retry/recovery policy is
//!   left to the caller.
//! * The properties payload is written without the `#comment`/`#timestamp`
//!   header lines `java.util.Properties.store` adds; both sides ignore
//!   comment lines when loading, so payloads stay mutually readable.
//! * The Base64 decoder accepts an unpadded final quantum of two or three
//!   characters (like `java.util.Base64.getDecoder`) and decodes malformed
//!   UTF-8 with replacement characters (like Kotlin's
//!   `String(bytes, UTF_8)`).
//! * At `flush` time the item selected at `open` is updated; the original
//!   re-runs its full record selection on every save.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use secret_service::blocking::SecretService;
use secret_service::EncryptionType;

use crate::properties::{self, Properties};
use crate::secret_store::{SecretStore, SecretStoreError};

/// Label of the keyring item, like the original's
/// `"Metrolist Desktop Secrets"`.
pub const ITEM_LABEL: &str = "Metrolist Desktop Secrets";

/// Prefix of the Base64 payload encoding, like the original's
/// `SINGLE_LINE_PAYLOAD_PREFIX`. The `#` makes builds that predate the
/// encoding read the record as an empty properties file instead of a bogus
/// key.
pub const PAYLOAD_PREFIX: &str = "#metrolist-base64:";

/// Marker key the original writes into the payload of an empty store
/// (`CLEAR_KEY`); it is stripped again on load.
pub const CLEAR_KEY: &str = "__metrolist_clear__";

/// Name of the `service` attribute ([`SERVICE_NAME`]).
pub const ATTRIBUTE_SERVICE: &str = "service";
/// Name of the `schema` attribute ([`SCHEMA_NAME`]).
pub const ATTRIBUTE_SCHEMA: &str = "schema";
/// Name of the `account` attribute ([`DEFAULT_ACCOUNT`]).
pub const ATTRIBUTE_ACCOUNT: &str = "account";
/// Value of the `service` attribute, like the original's
/// `"com.metrolist.desktop"`.
pub const SERVICE_NAME: &str = "com.metrolist.desktop";
/// Value of the `schema` attribute, like the original's
/// `"metrolist-settings"`.
pub const SCHEMA_NAME: &str = "metrolist-settings";
/// Default value of the `account` attribute, like the original's
/// `"desktop-secrets"` for an installed (non-portable) copy.
pub const DEFAULT_ACCOUNT: &str = "desktop-secrets";
/// Content type the secret is stored with, like the original's
/// `secret_value_new(..., "text/plain")`.
pub const SECRET_CONTENT_TYPE: &str = "text/plain";

/// Attribute map of the keyring item, as passed to the Secret Service
/// search/create calls.
pub type Attributes = BTreeMap<String, String>;

/// Returns the exact attribute set of the Metrolist keyring item for
/// `account`, ported 1:1 from the original's
/// `LinuxSecretServiceStore.attributes`.
#[must_use]
pub fn item_attributes(account: &str) -> Attributes {
    BTreeMap::from([
        (ATTRIBUTE_SERVICE.to_string(), SERVICE_NAME.to_string()),
        (ATTRIBUTE_SCHEMA.to_string(), SCHEMA_NAME.to_string()),
        (ATTRIBUTE_ACCOUNT.to_string(), account.to_string()),
    ])
}

/// Returns the `account` attribute value of a portable copy, like the
/// original's `"desktop-secrets-portable-$id"`.
#[must_use]
pub fn portable_account(portable_id: &str) -> String {
    format!("{DEFAULT_ACCOUNT}-portable-{portable_id}")
}

/// Encodes a properties payload like the original's
/// `encodeLinuxCredentialPayload`: [`PAYLOAD_PREFIX`] + Base64 (RFC 4648,
/// with padding, one line) of the UTF-8 bytes.
#[must_use]
pub fn encode_payload(payload: &str) -> String {
    format!("{PAYLOAD_PREFIX}{}", base64_encode(payload.as_bytes()))
}

/// Decodes a stored secret like the original's
/// `decodeLinuxCredentialPayload`: with the [`PAYLOAD_PREFIX`] prefix the
/// (trimmed) rest is Base64-decoded and interpreted as UTF-8 (malformed
/// sequences become replacement characters, like Kotlin's
/// `String(bytes, UTF_8)`); without the prefix the stored text is returned
/// unchanged.
///
/// # Errors
///
/// Returns [`SecretStoreError`] when the prefixed part is not valid Base64
/// (the original throws `IllegalArgumentException` there and skips the
/// record).
pub fn decode_payload(stored: &str) -> Result<String, SecretStoreError> {
    match stored.strip_prefix(PAYLOAD_PREFIX) {
        Some(rest) => {
            let decoded = base64_decode(rest.trim())?;
            Ok(String::from_utf8_lossy(&decoded).into_owned())
        }
        None => Ok(stored.to_string()),
    }
}

/// Secret Service backed [`SecretStore`], ported from the original's
/// `LinuxSecretServiceStore`.
///
/// The whole store lives in one keyring item (see the module doc); the
/// item's payload is loaded into memory at
/// [`SecretServiceStore::connect`] and kept there — external changes to
/// the keyring while the store is open are not picked up (same as the
/// original, which loads once). `put`/`remove` buffer in memory;
/// [`SecretStore::flush`] writes the whole payload back.
pub struct SecretServiceStore {
    backend: Box<dyn PayloadBackend>,
    attributes: Attributes,
    values: Properties,
    /// Object path of the item selected at open (or created by the first
    /// flush); `flush` updates this item.
    item_path: Option<String>,
}

impl SecretServiceStore {
    /// Connects to the Secret Service on the session bus and loads the
    /// existing Metrolist item (default account [`DEFAULT_ACCOUNT`]).
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] when the session bus or the Secret
    /// Service is unavailable, or when items match the attributes but none
    /// can be read or decoded (locked keyring, corrupt payload) — the
    /// caller should fall back to another [`SecretStore`] in that case
    /// instead of overwriting the item.
    pub fn connect() -> Result<Self, SecretStoreError> {
        Self::connect_with_account(DEFAULT_ACCOUNT)
    }

    /// Like [`SecretServiceStore::connect`], but with a custom `account`
    /// attribute value (portable copies use [`portable_account`]).
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] under the same conditions as
    /// [`SecretServiceStore::connect`].
    pub fn connect_with_account(account: &str) -> Result<Self, SecretStoreError> {
        Self::open(Box::new(ZbusBackend::connect()?), account)
    }

    /// Builds the store over `backend`, loading the persisted payload.
    fn open(backend: Box<dyn PayloadBackend>, account: &str) -> Result<Self, SecretStoreError> {
        let attributes = item_attributes(account);
        let outcome = backend.search(&attributes)?;
        let (values, item_path) = match select_payload(outcome)? {
            Some((values, path)) => (values, Some(path)),
            None => (Properties::new(), None),
        };
        Ok(Self {
            backend,
            attributes,
            values,
            item_path,
        })
    }

    /// The attributes of the keyring item this store reads and writes.
    #[must_use]
    pub fn attributes(&self) -> &Attributes {
        &self.attributes
    }
}

impl SecretStore for SecretServiceStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretStoreError> {
        Ok(self.values.get(key).cloned())
    }

    fn put(&mut self, key: &str, value: &str) -> Result<(), SecretStoreError> {
        self.values.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<bool, SecretStoreError> {
        Ok(self.values.remove(key).is_some())
    }

    fn contains(&self, key: &str) -> Result<bool, SecretStoreError> {
        Ok(self.values.contains_key(key))
    }

    fn keys(&self) -> Result<Vec<String>, SecretStoreError> {
        Ok(self.values.keys().cloned().collect())
    }

    fn flush(&mut self) -> Result<(), SecretStoreError> {
        let encoded = encode_payload(&serialize_values(&self.values));
        if let Some(path) = self.item_path.clone() {
            self.backend
                .update_secret(&self.attributes, &path, &encoded)
        } else {
            let path = self
                .backend
                .create_item(&self.attributes, ITEM_LABEL, &encoded)?;
            self.item_path = Some(path);
            Ok(())
        }
    }
}

impl fmt::Debug for SecretServiceStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Values are secrets and are deliberately redacted.
        f.debug_struct("SecretServiceStore")
            .field("attributes", &self.attributes)
            .field("keys", &self.values.keys().collect::<Vec<_>>())
            .field("item_path", &self.item_path)
            .finish()
    }
}

/// Serializes the in-memory values the way the original's save path does:
/// `java.util.Properties.store` of all pairs (via [`crate::properties`]),
/// plus the [`CLEAR_KEY`] marker when the store is empty, so the payload
/// never degrades to an ambiguous empty secret.
fn serialize_values(values: &Properties) -> String {
    let mut stored = values.clone();
    if stored.is_empty() {
        stored.insert(CLEAR_KEY.to_string(), "true".to_string());
    }
    properties::store(&stored)
}

/// One readable keyring item before payload decoding.
#[derive(Debug, Clone)]
struct RawCandidate {
    /// The stored secret text, still encoded.
    stored: String,
    modified: u64,
    /// D-Bus object path of the item.
    path: String,
}

/// Result of a backend item search, before payload decoding.
#[derive(Debug, Clone, Default)]
struct SearchOutcome {
    /// Items whose secret could be read (decoding happens in
    /// [`select_payload`]).
    readable: Vec<RawCandidate>,
    /// Whether items matched the attributes but could not be read (locked
    /// item or failed secret read).
    has_nonreadable_matches: bool,
}

/// A readable and decodable keyring item, mirroring the original's
/// `LinuxCredentialRecord`.
#[derive(Debug)]
struct Record {
    values: Properties,
    /// Like the original's `LinuxCredentialRecord.hasValues`: whether the
    /// decoded payload parses to a non-empty properties map (computed
    /// before the [`CLEAR_KEY`] removal).
    has_values: bool,
    modified: u64,
    path: String,
}

/// Ports `parseLinuxCredentialRecord` plus the [`CLEAR_KEY`] removal of the
/// original's `loadFromSecretService`. Returns `None` when the stored text
/// cannot be decoded — the original skips such records, too.
fn parse_record(candidate: RawCandidate) -> Option<Record> {
    let payload = decode_payload(&candidate.stored).ok()?;
    let mut values = properties::load(&payload);
    let has_values = !values.is_empty();
    values.remove(CLEAR_KEY);
    Some(Record {
        values,
        has_values,
        modified: candidate.modified,
        path: candidate.path,
    })
}

/// Selects the payload to load, porting the original's
/// `selectLinuxCredentialRecord` and the `Ready`/`Unreadable` outcomes of
/// `resolveLinuxCredentialSelection` (the interactive `Unlock` outcome is
/// not ported, see the module doc): among the readable and decodable
/// records the one *with values* wins, then the newest modification time,
/// then the object path. Returns `Ok(None)` when nothing matches at all,
/// and an error when items match but none is readable or decodable.
fn select_payload(
    outcome: SearchOutcome,
) -> Result<Option<(Properties, String)>, SecretStoreError> {
    let mut records = Vec::new();
    let mut has_matches = outcome.has_nonreadable_matches;
    for candidate in outcome.readable {
        has_matches = true;
        if let Some(record) = parse_record(candidate) {
            records.push(record);
        }
    }
    let best = records.into_iter().max_by(|a, b| {
        // maxWithOrNull(compareBy { it.hasValues }.thenBy { it.modified }.thenBy { it.path })
        (a.has_values, a.modified, &a.path).cmp(&(b.has_values, b.modified, &b.path))
    });
    match best {
        Some(record) => Ok(Some((record.values, record.path))),
        None if has_matches => Err(SecretStoreError::new(
            "Secret Service items match the Metrolist attributes but none is readable (locked keyring or undecodable payload)",
        )),
        None => Ok(None),
    }
}

/// Abstraction over the Secret Service D-Bus API so the store logic stays
/// testable without a session bus. Implemented by [`ZbusBackend`] in
/// production and by a fake in tests.
trait PayloadBackend {
    /// Searches the items matching `attributes`.
    fn search(&self, attributes: &Attributes) -> Result<SearchOutcome, SecretStoreError>;

    /// Replaces the secret of the item at `path` (which must match
    /// `attributes`) with `encoded`.
    fn update_secret(
        &self,
        attributes: &Attributes,
        path: &str,
        encoded: &str,
    ) -> Result<(), SecretStoreError>;

    /// Creates the item in the default collection, replacing an existing
    /// item with the same attributes; returns the new item's object path.
    fn create_item(
        &self,
        attributes: &Attributes,
        label: &str,
        encoded: &str,
    ) -> Result<String, SecretStoreError>;
}

/// [`PayloadBackend`] over the real Secret Service D-Bus API (the
/// `secret-service` crate's blocking API).
struct ZbusBackend {
    service: SecretService<'static>,
}

impl ZbusBackend {
    fn connect() -> Result<Self, SecretStoreError> {
        let service = SecretService::connect(EncryptionType::Dh).map_err(|error| {
            SecretStoreError::new(format!(
                "cannot connect to the Secret Service (org.freedesktop.secrets) on the session bus: {error}"
            ))
        })?;
        Ok(Self { service })
    }
}

/// Converts the store's attribute map into the `HashMap<&str, &str>` the
/// `secret-service` crate expects.
fn attribute_refs(attributes: &Attributes) -> HashMap<&str, &str> {
    attributes
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect()
}

impl PayloadBackend for ZbusBackend {
    fn search(&self, attributes: &Attributes) -> Result<SearchOutcome, SecretStoreError> {
        let result = self
            .service
            .search_items(attribute_refs(attributes))
            .map_err(|error| {
                SecretStoreError::new(format!("Secret Service item search failed: {error}"))
            })?;
        let mut outcome = SearchOutcome {
            readable: Vec::new(),
            has_nonreadable_matches: !result.locked.is_empty(),
        };
        for item in &result.unlocked {
            match item.get_secret() {
                Ok(secret) => outcome.readable.push(RawCandidate {
                    stored: String::from_utf8_lossy(&secret).into_owned(),
                    modified: item.get_modified().unwrap_or(0),
                    path: item.item_path.to_string(),
                }),
                Err(_) => outcome.has_nonreadable_matches = true,
            }
        }
        Ok(outcome)
    }

    fn update_secret(
        &self,
        attributes: &Attributes,
        path: &str,
        encoded: &str,
    ) -> Result<(), SecretStoreError> {
        let result = self
            .service
            .search_items(attribute_refs(attributes))
            .map_err(|error| {
                SecretStoreError::new(format!("Secret Service item search failed: {error}"))
            })?;
        let item = result
            .unlocked
            .iter()
            .find(|item| item.item_path.as_str() == path)
            .ok_or_else(|| {
                SecretStoreError::new(format!(
                    "the Secret Service item {path} is gone or locked; cannot update it"
                ))
            })?;
        item.set_secret(encoded.as_bytes(), SECRET_CONTENT_TYPE)
            .map_err(|error| {
                SecretStoreError::new(format!(
                    "cannot update the Secret Service item {path}: {error}"
                ))
            })
    }

    fn create_item(
        &self,
        attributes: &Attributes,
        label: &str,
        encoded: &str,
    ) -> Result<String, SecretStoreError> {
        let collection = self.service.get_default_collection().map_err(|error| {
            SecretStoreError::new(format!(
                "cannot resolve the default Secret Service collection: {error}"
            ))
        })?;
        let item = collection
            .create_item(
                label,
                attribute_refs(attributes),
                encoded.as_bytes(),
                true,
                SECRET_CONTENT_TYPE,
            )
            .map_err(|error| {
                SecretStoreError::new(format!(
                    "cannot create the Secret Service item in the default collection: {error}"
                ))
            })?;
        Ok(item.item_path.to_string())
    }
}

/// Base64 alphabet of `java.util.Base64.getEncoder` (RFC 4648 standard
/// alphabet).
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes `data` like `java.util.Base64.getEncoder().encodeToString`:
/// RFC 4648 standard alphabet, with `=` padding, no line breaks.
fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let b2 = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(BASE64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64_ALPHABET[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_ALPHABET[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Decodes like `java.util.Base64.getDecoder()`: standard alphabet, `=`
/// padding only as trailing characters of the final four-character quantum,
/// and an unpadded final quantum of two or three characters is accepted.
fn base64_decode(text: &str) -> Result<Vec<u8>, SecretStoreError> {
    fn value_of(byte: u8) -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some(u32::from(byte - b'A')),
            b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    fn invalid() -> SecretStoreError {
        SecretStoreError::new("invalid Base64 in the stored secret payload")
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3 + 3);
    let mut index = 0;
    while index < bytes.len() {
        let end = (index + 4).min(bytes.len());
        let quantum = &bytes[index..end];
        let is_last = end == bytes.len();
        let padding = quantum.iter().filter(|&&byte| byte == b'=').count();
        if padding > 2 || (padding > 0 && (!is_last || quantum.len() != 4)) {
            return Err(invalid());
        }
        let data_len = quantum.len() - padding;
        if data_len <= 1 || quantum[..data_len].contains(&b'=') {
            return Err(invalid());
        }
        let mut n = 0u32;
        for (position, &byte) in quantum[..data_len].iter().enumerate() {
            n |= value_of(byte).ok_or_else(invalid)? << (18 - 6 * position);
        }
        out.push((n >> 16) as u8);
        if data_len > 2 {
            out.push((n >> 8) as u8);
        }
        if data_len > 3 {
            out.push(n as u8);
        }
        index = end;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// State of the fake keyring, shared between the test and the backend
    /// double so calls remain inspectable after the backend is boxed into
    /// the store.
    #[derive(Default)]
    struct FakeState {
        /// The single item the fake keyring holds: (path, encoded payload,
        /// modified).
        item: Option<(String, String, u64)>,
        /// Preset search outcome; when set, `search` returns it instead of
        /// the stateful item.
        preset_outcome: Option<SearchOutcome>,
        /// Log of backend calls ("search", "update:<path>", "create").
        calls: Vec<String>,
        /// Arguments of every `create_item` call: (attributes, label,
        /// encoded payload).
        creates: Vec<(Attributes, String, String)>,
    }

    struct FakeBackend {
        state: Arc<Mutex<FakeState>>,
        /// Object path handed out by `create_item`.
        created_path: String,
    }

    impl PayloadBackend for FakeBackend {
        fn search(&self, _attributes: &Attributes) -> Result<SearchOutcome, SecretStoreError> {
            let mut state = self.state.lock().expect("lock fake state");
            state.calls.push("search".to_string());
            if let Some(outcome) = &state.preset_outcome {
                return Ok(outcome.clone());
            }
            Ok(match &state.item {
                Some((path, encoded, modified)) => SearchOutcome {
                    readable: vec![RawCandidate {
                        stored: encoded.clone(),
                        modified: *modified,
                        path: path.clone(),
                    }],
                    has_nonreadable_matches: false,
                },
                None => SearchOutcome::default(),
            })
        }

        fn update_secret(
            &self,
            _attributes: &Attributes,
            path: &str,
            encoded: &str,
        ) -> Result<(), SecretStoreError> {
            let mut state = self.state.lock().expect("lock fake state");
            state.calls.push(format!("update:{path}"));
            match &mut state.item {
                Some((item_path, item_encoded, _)) if item_path == path => {
                    *item_encoded = encoded.to_string();
                    Ok(())
                }
                _ => Err(SecretStoreError::new("fake keyring: no such item")),
            }
        }

        fn create_item(
            &self,
            attributes: &Attributes,
            label: &str,
            encoded: &str,
        ) -> Result<String, SecretStoreError> {
            let mut state = self.state.lock().expect("lock fake state");
            state.calls.push("create".to_string());
            state
                .creates
                .push((attributes.clone(), label.to_string(), encoded.to_string()));
            state.item = Some((self.created_path.clone(), encoded.to_string(), 1));
            Ok(self.created_path.clone())
        }
    }

    fn open_fake(state: Arc<Mutex<FakeState>>) -> SecretServiceStore {
        let backend = FakeBackend {
            state,
            created_path: "/fake/item1".to_string(),
        };
        SecretServiceStore::open(Box::new(backend), DEFAULT_ACCOUNT).expect("open fake store")
    }

    fn open_fake_with(outcome: SearchOutcome) -> Result<SecretServiceStore, SecretStoreError> {
        let state = Arc::new(Mutex::new(FakeState {
            preset_outcome: Some(outcome),
            ..FakeState::default()
        }));
        let backend = FakeBackend {
            state,
            created_path: "/fake/item1".to_string(),
        };
        SecretServiceStore::open(Box::new(backend), DEFAULT_ACCOUNT)
    }

    fn candidate(stored: String, modified: u64, path: &str) -> RawCandidate {
        RawCandidate {
            stored,
            modified,
            path: path.to_string(),
        }
    }

    #[test]
    fn attributes_match_the_kotlin_original() {
        // LinuxSecretServiceStore.attributes in PlatformSettings.desktop.kt.
        let expected = BTreeMap::from([
            (ATTRIBUTE_ACCOUNT.to_string(), "desktop-secrets".to_string()),
            (
                ATTRIBUTE_SCHEMA.to_string(),
                "metrolist-settings".to_string(),
            ),
            (
                ATTRIBUTE_SERVICE.to_string(),
                "com.metrolist.desktop".to_string(),
            ),
        ]);
        assert_eq!(item_attributes(DEFAULT_ACCOUNT), expected);
        assert_eq!(ITEM_LABEL, "Metrolist Desktop Secrets");
        // Portable copies get their own keyring entry (PortableMode.id).
        assert_eq!(
            portable_account("abc123"),
            "desktop-secrets-portable-abc123"
        );
        assert_eq!(
            item_attributes(&portable_account("abc123"))[ATTRIBUTE_ACCOUNT],
            "desktop-secrets-portable-abc123"
        );
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        // Vectors from RFC 4648 section 10 (same alphabet/padding as
        // java.util.Base64.getEncoder).
        for (raw, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64_encode(raw.as_bytes()), encoded, "encode {raw:?}");
            assert_eq!(
                base64_decode(encoded).expect("decode vector"),
                raw.as_bytes(),
                "decode {encoded:?}"
            );
        }
    }

    #[test]
    fn payload_encoding_roundtrips_like_the_original() {
        // Known vector: java.util.Base64.getEncoder().encodeToString("hello").
        assert_eq!(encode_payload("hello"), "#metrolist-base64:aGVsbG8=");
        assert_eq!(encode_payload(""), "#metrolist-base64:");
        // Roundtrip including empty string, Unicode and properties-special
        // characters.
        for value in [
            "",
            "hello",
            "Björk 🔑\nsecond line",
            "a=b:c#d!e\\f\t_gh",
            " leading and trailing ",
        ] {
            let encoded = encode_payload(value);
            assert!(encoded.starts_with(PAYLOAD_PREFIX));
            assert_eq!(decode_payload(&encoded).expect("decode"), value);
        }
        // Without the prefix the stored text is returned unchanged
        // (decodeLinuxCredentialPayload's else branch).
        assert_eq!(
            decode_payload("innerTubeCookie=cookie-value\n").expect("decode plain"),
            "innerTubeCookie=cookie-value\n"
        );
        // The original trims whitespace around the Base64 part.
        assert_eq!(
            decode_payload("#metrolist-base64: \taGVsbG8=\n").expect("decode trimmed"),
            "hello"
        );
        // java.util.Base64.getDecoder accepts an unpadded final quantum ...
        assert_eq!(
            decode_payload("#metrolist-base64:QQ").expect("decode unpadded"),
            "A"
        );
        assert_eq!(
            decode_payload("#metrolist-base64:aGVsbG8").expect("decode unpadded"),
            "hello"
        );
        // ... but rejects broken padding and foreign characters.
        assert!(decode_payload("#metrolist-base64:QQ=").is_err());
        assert!(decode_payload("#metrolist-base64:Q").is_err());
        assert!(decode_payload("#metrolist-base64:!!!!").is_err());
        assert!(decode_payload("#metrolist-base64:QQ==QQ==").is_err());
        assert!(decode_payload("#metrolist-base64:QU=JD").is_err());
    }

    #[test]
    fn buffering_flush_and_reopen_with_fake_backend() {
        let state = Arc::new(Mutex::new(FakeState::default()));
        let mut store = open_fake(Arc::clone(&state));
        // Empty keyring yields an empty store.
        assert_eq!(store.get("missing").expect("get").as_deref(), None);
        assert!(!store.contains("missing").expect("contains"));
        assert_eq!(store.keys().expect("keys"), Vec::<String>::new());
        assert_eq!(store.attributes(), &item_attributes(DEFAULT_ACCOUNT));

        // put/remove only touch memory: no create/update calls yet.
        store.put("b", "2").expect("put b");
        store.put("a", "1").expect("put a");
        store.put("a", "override").expect("put a again");
        assert_eq!(store.get("a").expect("get a").as_deref(), Some("override"));
        assert!(store.contains("a").expect("contains a"));
        // keys() is sorted ascending (BTreeMap order).
        assert_eq!(store.keys().expect("keys"), vec!["a", "b"]);
        {
            let state = state.lock().expect("lock");
            assert!(state.creates.is_empty(), "put must not write through");
            assert!(!state.calls.iter().any(|call| call.starts_with("update")));
        }

        // flush creates the item with the original's attributes, label and
        // payload encoding.
        store.flush().expect("flush");
        {
            let state = state.lock().expect("lock");
            assert_eq!(state.creates.len(), 1);
            let (attributes, label, encoded) = &state.creates[0];
            assert_eq!(*attributes, item_attributes(DEFAULT_ACCOUNT));
            assert_eq!(label, ITEM_LABEL);
            let payload = decode_payload(encoded).expect("decode stored payload");
            let parsed = properties::load(&payload);
            assert_eq!(parsed.get("a").map(String::as_str), Some("override"));
            assert_eq!(parsed.get("b").map(String::as_str), Some("2"));
        }

        // A second flush updates the item created by the first flush.
        store.put("c", "3").expect("put c");
        store.flush().expect("flush again");
        {
            let state = state.lock().expect("lock");
            assert_eq!(state.creates.len(), 1, "second flush must update");
            assert!(state.calls.iter().any(|call| call == "update:/fake/item1"));
            let (_, encoded, _) = state.item.as_ref().expect("item exists");
            let parsed = properties::load(&decode_payload(encoded).expect("decode"));
            assert_eq!(parsed.get("c").map(String::as_str), Some("3"));
        }

        // remove buffers too and reports existence per the trait contract.
        assert!(store.remove("a").expect("remove a"));
        assert!(!store.remove("a").expect("remove a again"));
        assert_eq!(store.get("a").expect("get a").as_deref(), None);
        assert!(!store.contains("a").expect("contains a"));
        store.flush().expect("flush after remove");

        // Reopening against the same fake keyring reloads the persisted
        // values (full encode/properties/decode roundtrip).
        let reopened = open_fake(Arc::clone(&state));
        assert_eq!(reopened.keys().expect("keys"), vec!["b", "c"]);
        assert_eq!(reopened.get("b").expect("get b").as_deref(), Some("2"));
        assert_eq!(reopened.get("c").expect("get c").as_deref(), Some("3"));
        assert_eq!(reopened.get("a").expect("get a").as_deref(), None);
    }

    #[test]
    fn empty_store_flush_writes_the_clear_key_marker() {
        let state = Arc::new(Mutex::new(FakeState::default()));
        let mut store = open_fake(Arc::clone(&state));
        store.flush().expect("flush empty store");
        {
            let state = state.lock().expect("lock");
            let (_, _, encoded) = &state.creates[0];
            let parsed = properties::load(&decode_payload(encoded).expect("decode"));
            // Like the original's save path: an empty store is persisted
            // with the CLEAR_KEY marker so the payload is not ambiguous.
            assert_eq!(parsed.len(), 1);
            assert_eq!(parsed.get(CLEAR_KEY).map(String::as_str), Some("true"));
        }
        // Reopening strips the marker again and yields an empty store.
        let reopened = open_fake(Arc::clone(&state));
        assert_eq!(reopened.keys().expect("keys"), Vec::<String>::new());
        assert_eq!(reopened.get(CLEAR_KEY).expect("get").as_deref(), None);
    }

    #[test]
    fn clear_key_is_stripped_on_load() {
        let outcome = SearchOutcome {
            readable: vec![candidate(
                encode_payload("__metrolist_clear__=true\nreal=value\n"),
                7,
                "/fake/item9",
            )],
            has_nonreadable_matches: false,
        };
        let store = open_fake_with(outcome).expect("open");
        assert_eq!(store.keys().expect("keys"), vec!["real"]);
        assert_eq!(store.get("real").expect("get").as_deref(), Some("value"));
        assert_eq!(store.get(CLEAR_KEY).expect("get").as_deref(), None);
    }

    #[test]
    fn legacy_payload_without_prefix_is_read() {
        // Payloads predating the Base64 encoding are plain properties text.
        let outcome = SearchOutcome {
            readable: vec![candidate(
                "innerTubeCookie=cookie-value\nlastFmSession=session\n".to_string(),
                5,
                "/fake/legacy",
            )],
            has_nonreadable_matches: false,
        };
        let store = open_fake_with(outcome).expect("open legacy payload");
        assert_eq!(
            store.keys().expect("keys"),
            vec!["innerTubeCookie", "lastFmSession"]
        );
        assert_eq!(
            store.get("innerTubeCookie").expect("get").as_deref(),
            Some("cookie-value")
        );
    }

    #[test]
    fn locked_or_unreadable_match_fails_open() {
        let outcome = SearchOutcome {
            readable: Vec::new(),
            has_nonreadable_matches: true,
        };
        let error = open_fake_with(outcome).expect_err("locked keyring must fail open");
        assert!(error.to_string().contains("none is readable"));
    }

    #[test]
    fn undecodable_payload_fails_open() {
        let outcome = SearchOutcome {
            readable: vec![candidate(
                "#metrolist-base64:!!!!".to_string(),
                1,
                "/fake/bad",
            )],
            has_nonreadable_matches: false,
        };
        assert!(open_fake_with(outcome).is_err());
    }

    #[test]
    fn record_selection_prefers_values_then_modified_then_path() {
        // Port of selectLinuxCredentialRecord:
        // maxWithOrNull(compareBy { hasValues }.thenBy { modified }.thenBy { path }).
        // hasValues outranks the modification time.
        let outcome = SearchOutcome {
            readable: vec![
                candidate(encode_payload(""), 99, "/fake/empty-newer"),
                candidate(encode_payload("k=v\n"), 1, "/fake/with-values"),
            ],
            has_nonreadable_matches: false,
        };
        let store = open_fake_with(outcome).expect("open");
        assert_eq!(store.keys().expect("keys"), vec!["k"]);

        // Newer modification time wins among records with values.
        let outcome = SearchOutcome {
            readable: vec![
                candidate(encode_payload("k=old\n"), 1, "/fake/a"),
                candidate(encode_payload("k=new\n"), 2, "/fake/b"),
            ],
            has_nonreadable_matches: false,
        };
        let store = open_fake_with(outcome).expect("open");
        assert_eq!(store.get("k").expect("get").as_deref(), Some("new"));

        // The object path breaks modification-time ties (max path wins).
        let outcome = SearchOutcome {
            readable: vec![
                candidate(encode_payload("k=A\n"), 5, "/fake/a"),
                candidate(encode_payload("k=B\n"), 5, "/fake/b"),
            ],
            has_nonreadable_matches: false,
        };
        let store = open_fake_with(outcome).expect("open");
        assert_eq!(store.get("k").expect("get").as_deref(), Some("B"));
    }

    #[test]
    fn store_is_object_safe_over_the_trait() {
        let state = Arc::new(Mutex::new(FakeState::default()));
        let mut store: Box<dyn SecretStore> = Box::new(open_fake(state));
        store.put("k", "v").expect("put");
        assert_eq!(store.get("k").expect("get").as_deref(), Some("v"));
        assert!(store.contains("k").expect("contains"));
        assert_eq!(store.keys().expect("keys"), vec!["k"]);
        store.flush().expect("flush");
        assert!(store.remove("k").expect("remove"));
        store.flush().expect("flush");
    }

    #[test]
    fn debug_redacts_secret_values() {
        let state = Arc::new(Mutex::new(FakeState::default()));
        let mut store = open_fake(state);
        store
            .put("innerTubeCookie", "top-secret-value")
            .expect("put");
        let debug = format!("{store:?}");
        assert!(
            debug.contains("innerTubeCookie"),
            "keys may appear: {debug}"
        );
        assert!(
            !debug.contains("top-secret-value"),
            "values must be redacted: {debug}"
        );
    }
}
