//! iced message tree.

use std::time::Duration;
use uuid::Uuid;

use crate::broker::Decision;
use crate::model::{Category, FieldKind};

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Activity,
    Window(iced::window::Event),
    SetupPass(String),
    SetupConfirm(String),
    CreateProfile,
    UnlockPass(String),
    Unlock,
    ChangeCur(String),
    ChangeNew(String),
    ChangeConf(String),
    ChangePassSave,
    ChangePassCancel,
    QueryChanged(String),
    NewVaultName(String),
    Lock,
    OpenChangePass,
    ToggleClients,
    CloseClients,
    OpenClients,
    ToggleAddVault,
    SelectAllVaults,
    SelectVault(Uuid),
    SelectAllCategories,
    SelectCategory(Category),
    AddVault,
    BeginRenameVault(Uuid),
    ConfirmDeleteVault(Uuid),
    DeleteVaultConfirmed,
    DeleteVaultCancel,
    RenameVaultName(String),
    RenameVaultSave,
    RenameVaultCancel,
    NewItem,
    SelectItem(Uuid),
    RequestDeleteItem(Uuid),
    DeleteItemCancel,
    DeleteItemConfirmed,
    MoveItem(Uuid),
    MoveItemTo(Uuid),
    MoveItemCancel,
    EditItem(Uuid),
    HideReveal,
    RevealField(Uuid),
    EditorTitle(String),
    EditorField { idx: usize, value: String },
    EditorSecretField { idx: usize, value: String },
    EditorStartSecretEdit(Uuid),
    EditorStopSecretEdit(Uuid),
    EditorPasteField(usize),
    EditorRemoveField(Uuid),
    EditorCustomLabel(String),
    EditorCustomKind(FieldKind),
    EditorAddCustomField,
    EditorSave,
    EditorCancel,
    CopyFieldRef(String),
    CopyClientSecret,
    DismissClientSecret,
    ClientName(String),
    ClientPath(String),
    RegisterClient,
    ClientToggle(Uuid, bool),
    ClientRemove(Uuid),
    ApprovalDecision(Uuid, Decision),
    ListSplitChanged(f32),
    CustomFieldKindPick(FieldKind),
}

impl Message {
    pub fn broker_poll_interval() -> Duration {
        Duration::from_millis(250)
    }
}