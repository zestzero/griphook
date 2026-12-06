//! Authenticated profile payload: vaults, items, fields.

use std::collections::HashSet;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::crypto::{self, CryptoError, MAX_PLAINTEXT};

pub const MAX_NAME_LEN: usize = 256;
pub const MAX_VALUE_LEN: usize = 64 * 1024;
pub const MAX_FIELDS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    InvalidPayload,
    Validation(&'static str),
    TooLarge,
    NotFound,
    Conflict(&'static str),
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPayload => f.write_str("Vault file is invalid"),
            Self::Validation(m) | Self::Conflict(m) => f.write_str(m),
            Self::TooLarge => f.write_str("Vault is too large to save"),
            Self::NotFound => f.write_str("Not found"),
        }
    }
}

impl std::error::Error for ModelError {}

impl From<CryptoError> for ModelError {
    fn from(value: CryptoError) -> Self {
        match value {
            CryptoError::TooLarge => Self::TooLarge,
            _ => Self::InvalidPayload,
        }
    }
}

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(s: String) -> Self {
        Self(s)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(mut self) -> String {
        std::mem::take(&mut self.0)
    }
}

impl Clone for SecretString {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl std::fmt::Debug for SecretString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretString([redacted])")
    }
}

impl PartialEq for SecretString {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for SecretString {}

impl Serialize for SecretString {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SecretString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(String::deserialize(deserializer)?))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Login,
    ApiCredential,
    SshKey,
    SecureNote,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Login => "Login",
            Self::ApiCredential => "API Credential",
            Self::SshKey => "SSH Key",
            Self::SecureNote => "Secure Note",
        }
    }

    pub fn all() -> [Category; 4] {
        [
            Self::Login,
            Self::ApiCredential,
            Self::SshKey,
            Self::SecureNote,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    Concealed,
    MultilineConcealed,
}

impl FieldKind {
    pub fn is_concealed(self) -> bool {
        matches!(self, Self::Concealed | Self::MultilineConcealed)
    }

    pub fn is_multiline(self) -> bool {
        matches!(self, Self::MultilineConcealed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub id: Uuid,
    pub label: String,
    pub kind: FieldKind,
    pub value: SecretString,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: Uuid,
    pub title: String,
    pub category: Category,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vault {
    pub id: Uuid,
    pub name: String,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub vaults: Vec<Vault>,
}

#[derive(Clone, Copy)]
struct PresetField {
    label: &'static str,
    kind: FieldKind,
    required: bool,
}

fn presets(category: Category) -> &'static [PresetField] {
    match category {
        Category::Login => &[
            PresetField {
                label: "Username",
                kind: FieldKind::Text,
                required: false,
            },
            PresetField {
                label: "Password",
                kind: FieldKind::Concealed,
                required: true,
            },
            PresetField {
                label: "Website",
                kind: FieldKind::Text,
                required: false,
            },
        ],
        Category::ApiCredential => &[
            PresetField {
                label: "Endpoint",
                kind: FieldKind::Text,
                required: false,
            },
            PresetField {
                label: "Token",
                kind: FieldKind::Concealed,
                required: true,
            },
        ],
        Category::SshKey => &[
            PresetField {
                label: "Public key",
                kind: FieldKind::Text,
                required: false,
            },
            PresetField {
                label: "Private key",
                kind: FieldKind::MultilineConcealed,
                required: true,
            },
        ],
        Category::SecureNote => &[PresetField {
            label: "Note",
            kind: FieldKind::MultilineConcealed,
            required: true,
        }],
    }
}

pub fn new_uuid_v4() -> Result<Uuid, ModelError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| ModelError::Validation("entropy failure"))?;
    // RFC 4122 version 4 / variant 1
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(Uuid::from_bytes(bytes))
}

fn has_controls(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}

fn has_controls_except_lf_tab(s: &str) -> bool {
    s.chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
}

pub fn normalize_name(raw: &str) -> Result<String, ModelError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_NAME_LEN || has_controls(trimmed) {
        return Err(ModelError::Validation(
            "Name must be 1–256 characters without controls",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_value(kind: FieldKind, value: &str, required: bool) -> Result<(), ModelError> {
    if value.len() > MAX_VALUE_LEN {
        return Err(ModelError::Validation("Value is too large"));
    }
    match kind {
        FieldKind::MultilineConcealed => {
            if has_controls_except_lf_tab(value) {
                return Err(ModelError::Validation("Value contains invalid controls"));
            }
        }
        FieldKind::Text | FieldKind::Concealed => {
            if has_controls(value) {
                return Err(ModelError::Validation("Value contains invalid controls"));
            }
        }
    }
    if required && value.trim().is_empty() {
        return Err(ModelError::Validation("Required value is empty"));
    }
    Ok(())
}

fn case_key(s: &str) -> String {
    s.to_lowercase()
}

impl Profile {
    pub fn new_personal() -> Result<Self, ModelError> {
        Ok(Self {
            vaults: vec![Vault {
                id: new_uuid_v4()?,
                name: "Personal".into(),
                items: Vec::new(),
            }],
        })
    }

    pub fn parse_json(bytes: &[u8]) -> Result<Self, ModelError> {
        let mut de = serde_json::Deserializer::from_slice(bytes);
        let profile = Profile::deserialize(&mut de).map_err(|_| ModelError::InvalidPayload)?;
        de.end().map_err(|_| ModelError::InvalidPayload)?;
        profile.validate()?;
        Ok(profile)
    }

    pub fn to_json(&self) -> Result<Zeroizing<Vec<u8>>, ModelError> {
        self.validate()?;
        let bytes: Zeroizing<Vec<u8>> = Zeroizing::new(
            serde_json::to_vec(self).map_err(|_| ModelError::InvalidPayload)?,
        );
        if bytes.len() > MAX_PLAINTEXT {
            return Err(ModelError::TooLarge);
        }
        Ok(bytes)
    }

    pub fn validate(&self) -> Result<(), ModelError> {
        if self.vaults.is_empty() {
            return Err(ModelError::Validation("At least one vault is required"));
        }
        let mut vault_ids = HashSet::new();
        let mut vault_names = HashSet::new();
        let mut item_ids = HashSet::new();
        let mut field_ids = HashSet::new();
        for vault in &self.vaults {
            if vault.id.is_nil() || !vault_ids.insert(vault.id) {
                return Err(ModelError::InvalidPayload);
            }
            let name = normalize_name(&vault.name)?;
            if name != vault.name {
                return Err(ModelError::InvalidPayload);
            }
            if !vault_names.insert(case_key(&vault.name)) {
                return Err(ModelError::Validation("Duplicate vault name"));
            }
            for item in &vault.items {
                if item.id.is_nil() || !item_ids.insert(item.id) {
                    return Err(ModelError::InvalidPayload);
                }
                let title = normalize_name(&item.title)?;
                if title != item.title {
                    return Err(ModelError::InvalidPayload);
                }
                validate_item_fields(item)?;
                for field in &item.fields {
                    if field.id.is_nil() || !field_ids.insert(field.id) {
                        return Err(ModelError::InvalidPayload);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn vault_index(&self, id: Uuid) -> Result<usize, ModelError> {
        self.vaults
            .iter()
            .position(|v| v.id == id)
            .ok_or(ModelError::NotFound)
    }

    pub fn find_item(&self, item_id: Uuid) -> Result<(usize, usize), ModelError> {
        for (vi, vault) in self.vaults.iter().enumerate() {
            if let Some(ii) = vault.items.iter().position(|it| it.id == item_id) {
                return Ok((vi, ii));
            }
        }
        Err(ModelError::NotFound)
    }
}

fn validate_item_fields(item: &Item) -> Result<(), ModelError> {
    let preset = presets(item.category);
    if item.fields.len() > MAX_FIELDS {
        return Err(ModelError::Validation("Too many fields"));
    }
    if item.fields.len() < preset.len() {
        return Err(ModelError::InvalidPayload);
    }
    let mut labels = HashSet::new();
    for (i, field) in item.fields.iter().enumerate() {
        let label = normalize_name(&field.label)?;
        if label != field.label {
            return Err(ModelError::InvalidPayload);
        }
        if !labels.insert(case_key(&field.label)) {
            return Err(ModelError::Validation("Duplicate field label"));
        }
        let required = if i < preset.len() {
            let p = &preset[i];
            if field.label != p.label || field.kind != p.kind {
                return Err(ModelError::InvalidPayload);
            }
            p.required
        } else {
            false
        };
        validate_value(field.kind, field.value.as_str(), required)?;
    }
    Ok(())
}

pub fn blank_item(category: Category, title: &str) -> Result<Item, ModelError> {
    let title = normalize_name(title)?;
    let mut fields = Vec::new();
    for p in presets(category) {
        fields.push(Field {
            id: new_uuid_v4()?,
            label: p.label.into(),
            kind: p.kind,
            value: SecretString::new(String::new()),
        });
    }
    Ok(Item {
        id: new_uuid_v4()?,
        title,
        category,
        fields,
    })
}

pub fn ensure_custom_field(item: &mut Item, label: &str, kind: FieldKind) -> Result<(), ModelError> {
    if item.fields.len() >= MAX_FIELDS {
        return Err(ModelError::Validation("Too many fields"));
    }
    let label = normalize_name(label)?;
    let key = case_key(&label);
    if item
        .fields
        .iter()
        .any(|f| case_key(&f.label) == key)
    {
        return Err(ModelError::Validation("Duplicate field label"));
    }
    item.fields.push(Field {
        id: new_uuid_v4()?,
        label,
        kind,
        value: SecretString::new(String::new()),
    });
    Ok(())
}

pub fn remove_custom_field(item: &mut Item, field_id: Uuid) -> Result<(), ModelError> {
    let preset_len = presets(item.category).len();
    let idx = item
        .fields
        .iter()
        .position(|f| f.id == field_id)
        .ok_or(ModelError::NotFound)?;
    if idx < preset_len {
        return Err(ModelError::Validation("Cannot remove built-in field"));
    }
    item.fields.remove(idx);
    Ok(())
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub vault_id: Uuid,
    pub vault_name: String,
    pub item_id: Uuid,
    pub title: String,
    pub category: Category,
    pub short_id: String,
}

pub fn search_items(
    profile: &Profile,
    vault_filter: Option<Uuid>,
    category_filter: Option<Category>,
    query: &str,
) -> Vec<SearchHit> {
    let q = query.trim().to_lowercase();
    let mut hits = Vec::new();
    for vault in &profile.vaults {
        if let Some(fid) = vault_filter {
            if vault.id != fid {
                continue;
            }
        }
        for item in &vault.items {
            if let Some(cat) = category_filter {
                if item.category != cat {
                    continue;
                }
            }
            if !q.is_empty() && !item.title.to_lowercase().contains(&q) {
                continue;
            }
            let short = item.id.as_hyphenated().to_string();
            hits.push(SearchHit {
                vault_id: vault.id,
                vault_name: vault.name.clone(),
                item_id: item.id,
                title: item.title.clone(),
                category: item.category,
                short_id: short[..8].to_string(),
            });
        }
    }
    hits.sort_by(|a, b| {
        (
            a.title.to_lowercase(),
            a.vault_name.to_lowercase(),
            a.item_id,
        )
            .cmp(&(
                b.title.to_lowercase(),
                b.vault_name.to_lowercase(),
                b.item_id,
            ))
    });
    hits
}

/// Inverse operation for a successful mutation (no full catalog clone).
pub enum Inverse {
    ReplaceItem {
        vault_id: Uuid,
        index: usize,
        previous: Option<Item>,
    },
    InsertItem {
        vault_id: Uuid,
        index: usize,
    },
    MoveItem {
        from_vault: Uuid,
        from_index: usize,
        to_vault: Uuid,
        to_index: usize,
        item: Item,
    },
    ReplaceVault {
        index: usize,
        previous: Vault,
    },
    InsertVault {
        index: usize,
    },
    RemoveVault {
        index: usize,
        vault: Vault,
    },
    SwapProfile {
        previous: Profile,
    },
}

impl Inverse {
    pub fn apply(self, profile: &mut Profile) {
        match self {
            Self::ReplaceItem {
                vault_id,
                index,
                previous,
            } => {
                if let Ok(vi) = profile.vault_index(vault_id) {
                    match previous {
                        Some(item) => {
                            if index < profile.vaults[vi].items.len() {
                                profile.vaults[vi].items[index] = item;
                            }
                        }
                        None => {
                            if index < profile.vaults[vi].items.len() {
                                profile.vaults[vi].items.remove(index);
                            }
                        }
                    }
                }
            }
            Self::InsertItem { vault_id, index } => {
                if let Ok(vi) = profile.vault_index(vault_id) {
                    if index < profile.vaults[vi].items.len() {
                        profile.vaults[vi].items.remove(index);
                    }
                }
            }
            Self::MoveItem {
                from_vault,
                from_index,
                to_vault,
                to_index,
                item,
            } => {
                if let Ok(ti) = profile.vault_index(to_vault) {
                    if to_index < profile.vaults[ti].items.len() {
                        profile.vaults[ti].items.remove(to_index);
                    }
                }
                if let Ok(fi) = profile.vault_index(from_vault) {
                    let idx = from_index.min(profile.vaults[fi].items.len());
                    profile.vaults[fi].items.insert(idx, item);
                }
            }
            Self::ReplaceVault { index, previous } => {
                if index < profile.vaults.len() {
                    profile.vaults[index] = previous;
                }
            }
            Self::InsertVault { index } => {
                if index < profile.vaults.len() {
                    profile.vaults.remove(index);
                }
            }
            Self::RemoveVault { index, vault } => {
                let idx = index.min(profile.vaults.len());
                profile.vaults.insert(idx, vault);
            }
            Self::SwapProfile { previous } => {
                *profile = previous;
            }
        }
    }
}

pub fn add_vault(profile: &mut Profile, name: &str) -> Result<Inverse, ModelError> {
    let name = normalize_name(name)?;
    let key = case_key(&name);
    if profile
        .vaults
        .iter()
        .any(|v| case_key(&v.name) == key)
    {
        return Err(ModelError::Conflict("Vault name already exists"));
    }
    let vault = Vault {
        id: new_uuid_v4()?,
        name,
        items: Vec::new(),
    };
    let index = profile.vaults.len();
    profile.vaults.push(vault);
    Ok(Inverse::InsertVault { index })
}

pub fn rename_vault(profile: &mut Profile, vault_id: Uuid, name: &str) -> Result<Inverse, ModelError> {
    let name = normalize_name(name)?;
    let key = case_key(&name);
    let index = profile.vault_index(vault_id)?;
    if profile
        .vaults
        .iter()
        .enumerate()
        .any(|(i, v)| i != index && case_key(&v.name) == key)
    {
        return Err(ModelError::Conflict("Vault name already exists"));
    }
    let previous = profile.vaults[index].clone();
    profile.vaults[index].name = name;
    Ok(Inverse::ReplaceVault { index, previous })
}

pub fn delete_vault(profile: &mut Profile, vault_id: Uuid) -> Result<Inverse, ModelError> {
    if profile.vaults.len() <= 1 {
        return Err(ModelError::Conflict("Cannot delete the last vault"));
    }
    let index = profile.vault_index(vault_id)?;
    if !profile.vaults[index].items.is_empty() {
        return Err(ModelError::Conflict("Vault is not empty"));
    }
    let vault = profile.vaults.remove(index);
    Ok(Inverse::RemoveVault { index, vault })
}

pub fn upsert_item(
    profile: &mut Profile,
    vault_id: Uuid,
    item: Item,
    replace_id: Option<Uuid>,
) -> Result<Inverse, ModelError> {
    validate_item_fields(&item)?;
    let title = normalize_name(&item.title)?;
    if title != item.title {
        return Err(ModelError::InvalidPayload);
    }
    let vi = profile.vault_index(vault_id)?;
    if let Some(rid) = replace_id {
        let (found_v, found_i) = profile.find_item(rid)?;
        if found_v != vi {
            return Err(ModelError::Validation("Item not in selected vault"));
        }
        if item.id != rid {
            return Err(ModelError::InvalidPayload);
        }
        let previous = Some(profile.vaults[vi].items[found_i].clone());
        profile.vaults[vi].items[found_i] = item;
        Ok(Inverse::ReplaceItem {
            vault_id,
            index: found_i,
            previous,
        })
    } else {
        // New item: ensure unique id
        if profile.find_item(item.id).is_ok() {
            return Err(ModelError::InvalidPayload);
        }
        let index = profile.vaults[vi].items.len();
        profile.vaults[vi].items.push(item);
        Ok(Inverse::InsertItem { vault_id, index })
    }
}

pub fn delete_item(profile: &mut Profile, item_id: Uuid) -> Result<Inverse, ModelError> {
    let (vi, ii) = profile.find_item(item_id)?;
    let vault_id = profile.vaults[vi].id;
    let previous = Some(profile.vaults[vi].items.remove(ii));
    Ok(Inverse::ReplaceItem {
        vault_id,
        index: ii,
        previous,
    })
}

pub fn move_item(
    profile: &mut Profile,
    item_id: Uuid,
    dest_vault: Uuid,
) -> Result<Inverse, ModelError> {
    let (from_vi, from_ii) = profile.find_item(item_id)?;
    let from_vault = profile.vaults[from_vi].id;
    if from_vault == dest_vault {
        return Err(ModelError::Validation("Destination must differ"));
    }
    let to_vi = profile.vault_index(dest_vault)?;
    let item = profile.vaults[from_vi].items.remove(from_ii);
    let to_index = profile.vaults[to_vi].items.len();
    let moved = item.clone();
    profile.vaults[to_vi].items.push(item);
    Ok(Inverse::MoveItem {
        from_vault,
        from_index: from_ii,
        to_vault: dest_vault,
        to_index,
        item: moved,
    })
}

pub fn seal_profile(
    profile: &Profile,
    key: &crypto::Key,
    salt: &crypto::Salt,
) -> Result<Vec<u8>, ModelError> {
    let plain = profile.to_json()?;
    crypto::seal(&plain, key, salt).map_err(Into::into)
}

pub fn open_profile(
    file: &[u8],
    passphrase: &[u8],
) -> Result<(crypto::Key, crypto::Salt, Profile), ModelError> {
    let (key, salt, plain) = crypto::open(file, passphrase).map_err(|e| match e {
        CryptoError::UnlockFailed => ModelError::Validation(
            // surface via session layer mapping
            "unlock",
        ),
        CryptoError::UnsupportedVersion => ModelError::Validation("unsupported"),
        CryptoError::InvalidVault => ModelError::InvalidPayload,
        other => other.into(),
    })?;
    // Remap unlock messages at session; keep parse strict here.
    if plain.is_empty() {
        // still parse
    }
    let profile = Profile::parse_json(&plain).map_err(|_| ModelError::InvalidPayload)?;
    Ok((key, salt, profile))
}

/// Lower-level open that preserves crypto error kinds for UI mapping.
pub fn open_profile_crypto(
    file: &[u8],
    passphrase: &[u8],
) -> Result<(crypto::Key, crypto::Salt, Profile), CryptoError> {
    let (key, salt, plain) = crypto::open(file, passphrase)?;
    Profile::parse_json(&plain).map(|p| (key, salt, p)).map_err(|_| CryptoError::InvalidVault)
}

#[cfg(test)]
mod vault_model_tests {
    use super::*;

    fn phrase() -> &'static [u8] {
        b"synthetic-test-pass"
    }

    #[test]
    fn vault_categories_search_move_and_guards() {
        let mut profile = Profile::new_personal().unwrap();
        let personal = profile.vaults[0].id;
        add_vault(&mut profile, "Work").unwrap();
        let work = profile.vaults[1].id;

        let mut login = blank_item(Category::Login, "Shared Title").unwrap();
        login.fields[1].value = SecretString::new("login-secret-token".into());
        let login_id = login.id;
        upsert_item(&mut profile, personal, login, None).unwrap();

        let mut api = blank_item(Category::ApiCredential, "Shared Title").unwrap();
        api.fields[1].value = SecretString::new("api-secret-token".into());
        upsert_item(&mut profile, work, api, None).unwrap();

        let mut ssh = blank_item(Category::SshKey, "Deploy").unwrap();
        ssh.fields[1].value = SecretString::new("line1\nline2".into());
        upsert_item(&mut profile, personal, ssh, None).unwrap();

        let mut note = blank_item(Category::SecureNote, "Memo").unwrap();
        note.fields[0].value = SecretString::new("note body".into());
        ensure_custom_field(&mut note, "Extra", FieldKind::Concealed).unwrap();
        note.fields.last_mut().unwrap().value = SecretString::new("custom-secret".into());
        upsert_item(&mut profile, personal, note, None).unwrap();

        let hits = search_items(&profile, None, None, "shared");
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|h| h.title == "Shared Title"));
        assert_eq!(
            search_items(&profile, None, Some(Category::Login), "shared").len(),
            1
        );
        // token must not match search
        assert!(search_items(&profile, None, None, "login-secret-token").is_empty());
        assert!(search_items(&profile, None, None, "api-secret-token").is_empty());

        move_item(&mut profile, login_id, work).unwrap();
        let (vi, ii) = profile.find_item(login_id).unwrap();
        assert_eq!(profile.vaults[vi].id, work);
        assert_eq!(profile.vaults[vi].items[ii].id, login_id);
        assert_eq!(
            profile.vaults[vi].items[ii].fields[1].value.as_str(),
            "login-secret-token"
        );

        assert!(delete_vault(&mut profile, work).is_err());
        assert!(delete_vault(&mut profile, personal).is_err());

        // duplicate labels rejected
        let mut bad = blank_item(Category::Login, "X").unwrap();
        bad.fields[1].value = SecretString::new("pw".into());
        bad.fields.push(Field {
            id: new_uuid_v4().unwrap(),
            label: "Password".into(),
            kind: FieldKind::Text,
            value: SecretString::new(String::new()),
        });
        assert!(upsert_item(&mut profile, personal, bad, None).is_err());

        let json = profile.to_json().unwrap();
        let salt = crypto::Salt(crypto::random_bytes().unwrap());
        let key = crypto::derive_key(phrase(), &salt).unwrap();
        let file = crypto::seal(&json, &key, &salt).unwrap();
        assert!(!file.windows(11).any(|w| w == b"login-secre"));
        assert!(!file.windows(8).any(|w| w == b"Personal"));
        let reopened = open_profile_crypto(&file, phrase()).unwrap().2;
        assert_eq!(reopened.vaults.len(), 2);
        let ssh_item = reopened.vaults[0]
            .items
            .iter()
            .find(|i| i.title == "Deploy")
            .unwrap();
        assert!(ssh_item.fields[1].value.as_str().contains('\n'));
    }

    #[test]
    fn vault_reject_oversized_value_and_duplicate_ids() {
        let mut profile = Profile::new_personal().unwrap();
        let vid = profile.vaults[0].id;
        let mut item = blank_item(Category::Login, "Big").unwrap();
        item.fields[1].value = SecretString::new("x".repeat(MAX_VALUE_LEN + 1));
        assert!(upsert_item(&mut profile, vid, item, None).is_err());

        let mut a = blank_item(Category::SecureNote, "A").unwrap();
        a.fields[0].value = SecretString::new("ok".into());
        let mut b = a.clone();
        b.title = "B".into();
        upsert_item(&mut profile, vid, a, None).unwrap();
        assert!(upsert_item(&mut profile, vid, b, None).is_err());
    }
}
