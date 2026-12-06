//! Registered broker clients and griphook:// field references (P1a).
//! Client metadata is not secret but is owner-sensitive; stored mode 0600.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::{self, ModelError};
use crate::store::{ProfileStore, StoreError};

pub const CLIENTS_FILE: &str = "clients.json";
pub const MAX_CLIENTS: usize = 64;
pub const MAX_CLIENT_NAME: usize = 256;
pub const MAX_ROOT_PATH: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientsError {
    Store(StoreError),
    Model(ModelError),
    Invalid(&'static str),
    NotFound,
    Conflict(&'static str),
}

impl std::fmt::Display for ClientsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(e) => e.fmt(f),
            Self::Model(e) => e.fmt(f),
            Self::Invalid(m) | Self::Conflict(m) => f.write_str(m),
            Self::NotFound => f.write_str("Client not found"),
        }
    }
}

impl std::error::Error for ClientsError {}

impl From<StoreError> for ClientsError {
    fn from(value: StoreError) -> Self {
        Self::Store(value)
    }
}

impl From<ModelError> for ClientsError {
    fn from(value: ModelError) -> Self {
        Self::Model(value)
    }
}

/// Opaque field reference safe to store in project config (not a credential).
pub fn field_ref(item_id: Uuid, field_id: Uuid) -> String {
    format!("griphook:v1/item/{item_id}/field/{field_id}")
}

pub fn parse_field_ref(s: &str) -> Result<(Uuid, Uuid), ClientsError> {
    let rest = s
        .strip_prefix("griphook:v1/item/")
        .ok_or(ClientsError::Invalid("Invalid griphook ref"))?;
    let (item_s, field_s) = rest
        .split_once("/field/")
        .ok_or(ClientsError::Invalid("Invalid griphook ref"))?;
    let item_id = Uuid::parse_str(item_s).map_err(|_| ClientsError::Invalid("Invalid item id"))?;
    let field_id =
        Uuid::parse_str(field_s).map_err(|_| ClientsError::Invalid("Invalid field id"))?;
    if item_id.is_nil() || field_id.is_nil() {
        return Err(ClientsError::Invalid("Invalid griphook ref"));
    }
    Ok((item_id, field_id))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientRecord {
    pub client_id: Uuid,
    pub name: String,
    pub root_path: String,
    pub enabled: bool,
    pub created_at_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ClientRegistry {
    pub clients: Vec<ClientRecord>,
}

impl ClientRegistry {
    pub fn load(store: &ProfileStore) -> Result<Self, ClientsError> {
        match store.read_owner_file(CLIENTS_FILE) {
            Ok(bytes) if bytes.is_empty() => Ok(Self::default()),
            Ok(bytes) => {
                let reg: ClientRegistry = serde_json::from_slice(&bytes)
                    .map_err(|_| ClientsError::Invalid("Invalid clients file"))?;
                reg.validate()?;
                Ok(reg)
            }
            Err(StoreError::NotFound) => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, store: &ProfileStore) -> Result<(), ClientsError> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|_| ClientsError::Invalid("Could not serialize clients"))?;
        store.commit_owner_file(CLIENTS_FILE, &bytes)?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ClientsError> {
        if self.clients.len() > MAX_CLIENTS {
            return Err(ClientsError::Invalid("Too many clients"));
        }
        let mut ids = std::collections::HashSet::new();
        for c in &self.clients {
            if !ids.insert(c.client_id) || c.client_id.is_nil() {
                return Err(ClientsError::Invalid("Duplicate or nil client id"));
            }
            validate_client_name(&c.name)?;
            validate_root_path(&c.root_path)?;
        }
        Ok(())
    }

    pub fn register(&mut self, name: &str, root_path: &str) -> Result<Uuid, ClientsError> {
        let name = normalize_client_name(name)?;
        let root_path = normalize_root_path(root_path)?;
        if self.clients.len() >= MAX_CLIENTS {
            return Err(ClientsError::Invalid("Too many clients"));
        }
        if self
            .clients
            .iter()
            .any(|c| c.root_path == root_path && c.enabled)
        {
            return Err(ClientsError::Conflict(
                "An enabled client already uses this path",
            ));
        }
        let client_id = model::new_uuid_v4()?;
        let created_at_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.clients.push(ClientRecord {
            client_id,
            name,
            root_path,
            enabled: true,
            created_at_unix,
        });
        Ok(client_id)
    }

    pub fn set_enabled(&mut self, client_id: Uuid, enabled: bool) -> Result<(), ClientsError> {
        let c = self
            .clients
            .iter_mut()
            .find(|c| c.client_id == client_id)
            .ok_or(ClientsError::NotFound)?;
        c.enabled = enabled;
        Ok(())
    }

    pub fn remove(&mut self, client_id: Uuid) -> Result<(), ClientsError> {
        let before = self.clients.len();
        self.clients.retain(|c| c.client_id != client_id);
        if self.clients.len() == before {
            return Err(ClientsError::NotFound);
        }
        Ok(())
    }

    pub fn get(&self, client_id: Uuid) -> Option<&ClientRecord> {
        self.clients.iter().find(|c| c.client_id == client_id)
    }
}

fn normalize_client_name(raw: &str) -> Result<String, ClientsError> {
    let t = raw.trim();
    if t.is_empty() || t.len() > MAX_CLIENT_NAME {
        return Err(ClientsError::Invalid("Client name must be 1–256 bytes"));
    }
    if t.chars().any(|c| c.is_control()) {
        return Err(ClientsError::Invalid("Client name has control characters"));
    }
    Ok(t.to_string())
}

fn validate_client_name(name: &str) -> Result<(), ClientsError> {
    normalize_client_name(name).map(|_| ())
}

fn normalize_root_path(raw: &str) -> Result<String, ClientsError> {
    let t = raw.trim();
    if t.is_empty() || t.len() > MAX_ROOT_PATH {
        return Err(ClientsError::Invalid("Root path must be 1–1024 bytes"));
    }
    let path = PathBuf::from(t);
    if !path.is_absolute() {
        return Err(ClientsError::Invalid("Root path must be absolute"));
    }
    // Reject .. components before canonicalize (path may not exist yet).
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(ClientsError::Invalid("Root path must not contain .."));
    }
    // Canonicalize when the path exists; otherwise keep normalized absolute form.
    let canonical = std::fs::canonicalize(&path).unwrap_or(path);
    let s = canonical.to_string_lossy().into_owned();
    if s.len() > MAX_ROOT_PATH {
        return Err(ClientsError::Invalid("Root path too long"));
    }
    Ok(s)
}

fn validate_root_path(path: &str) -> Result<(), ClientsError> {
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err(ClientsError::Invalid("Root path must be absolute"));
    }
    if path.is_empty() || path.len() > MAX_ROOT_PATH {
        return Err(ClientsError::Invalid("Invalid root path"));
    }
    if path.chars().any(|c| c.is_control()) {
        return Err(ClientsError::Invalid("Root path has control characters"));
    }
    Ok(())
}

#[cfg(test)]
mod vault_clients_tests {
    use super::*;
    use crate::store::ProfileStore;

    #[test]
    fn vault_field_ref_roundtrip() {
        let i = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
        let f = Uuid::parse_str("00000000-0000-4000-8000-000000000002").unwrap();
        let r = field_ref(i, f);
        assert_eq!(parse_field_ref(&r).unwrap(), (i, f));
        assert!(parse_field_ref("not-a-ref").is_err());
    }

    #[test]
    fn vault_clients_register_persist() {
        let home = tempfile::TempDir::new().unwrap();
        let mut perms = std::fs::metadata(home.path()).unwrap().permissions();
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(0o700);
        std::fs::set_permissions(home.path(), perms).unwrap();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let mut reg = ClientRegistry::load(&store).unwrap();
        assert!(reg.clients.is_empty());
        let id = reg
            .register("demo skill", home.path().to_str().unwrap())
            .unwrap();
        reg.save(&store).unwrap();
        let mut reg2 = ClientRegistry::load(&store).unwrap();
        assert_eq!(reg2.clients.len(), 1);
        assert_eq!(reg2.clients[0].client_id, id);
        assert!(reg2.clients[0].enabled);
        reg2.get(id).unwrap();
        reg2.set_enabled(id, false).unwrap();
        reg2.save(&store).unwrap();
        assert!(!ClientRegistry::load(&store).unwrap().clients[0].enabled);
        reg2.remove(id).unwrap();
        reg2.save(&store).unwrap();
        assert!(ClientRegistry::load(&store).unwrap().clients.is_empty());
    }
}
