//! iced update logic.

use iced::Task;
use uuid::Uuid;

use crate::model::{ensure_custom_field, remove_custom_field, Category, FieldKind, SecretString};
use crate::session::{take_paste_text, Session};

use super::app::{App, ItemDraft, Screen};
use super::message::Message;
use super::widgets::zeroize_string;
use zeroize::Zeroizing;

pub fn update(app: &mut App, message: Message) -> Task<Message> {
    match &message {
        Message::Tick | Message::Window(_) => {}
        _ => app.note_activity(),
    }

    match message {
        Message::Tick => {
            app.tick_policy();
            Task::none()
        }
        Message::Activity => {
            app.note_activity();
            Task::none()
        }
        Message::Window(evt) => {
            use iced::window::Event;
            match evt {
                Event::Focused => app.handle_focus(true),
                Event::Unfocused => app.handle_focus(false),
                _ => {}
            }
            Task::none()
        }
        Message::SetupPass(s) => {
            app.setup_pass = s;
            Task::none()
        }
        Message::SetupConfirm(s) => {
            app.setup_confirm = s;
            Task::none()
        }
        Message::CreateProfile => {
            let pass = Zeroizing::new(app.setup_pass.as_bytes().to_vec());
            let conf = Zeroizing::new(app.setup_confirm.as_bytes().to_vec());
            if let Some(session) = &mut app.session {
                match session.create_profile(pass.as_ref(), conf.as_ref()) {
                    Ok(()) => {
                        zeroize_string(&mut app.setup_pass);
                        zeroize_string(&mut app.setup_confirm);
                        app.error = None;
                        app.screen = Screen::Main;
                        app.broker_on_unlock();
                    }
                    Err(e) => app.error = Some(App::map_err(e)),
                }
            }
            Task::none()
        }
        Message::UnlockPass(s) => {
            app.unlock_pass = s;
            Task::none()
        }
        Message::Unlock => do_unlock(app),
        Message::ChangeCur(s) => {
            app.change_cur = s;
            Task::none()
        }
        Message::ChangeNew(s) => {
            app.change_new = s;
            Task::none()
        }
        Message::ChangeConf(s) => {
            app.change_confirm = s;
            Task::none()
        }
        Message::ChangePassSave => {
            let cur = Zeroizing::new(app.change_cur.as_bytes().to_vec());
            let newp = Zeroizing::new(app.change_new.as_bytes().to_vec());
            let conf = Zeroizing::new(app.change_confirm.as_bytes().to_vec());
            if let Some(session) = app.session.as_mut() {
                match session.change_passphrase(cur.as_ref(), newp.as_ref(), conf.as_ref()) {
                    Ok(()) => {
                        app.clear_sensitive_inputs();
                        app.change_pass_open = false;
                        app.screen = Screen::Unlock;
                        app.input_epoch = app.input_epoch.saturating_add(1);
                    }
                    Err(e) => app.error = Some(App::map_err(e)),
                }
            }
            Task::none()
        }
        Message::ChangePassCancel => {
            zeroize_string(&mut app.change_cur);
            zeroize_string(&mut app.change_new);
            zeroize_string(&mut app.change_confirm);
            app.change_pass_open = false;
            Task::none()
        }
        Message::QueryChanged(q) => {
            if let Some(s) = app.session.as_mut() {
                s.query = q;
            }
            Task::none()
        }
        Message::NewVaultName(n) => {
            app.new_vault_name = n;
            Task::none()
        }
        Message::Lock => {
            if let Some(session) = app.session.as_mut() {
                session.lock();
            }
            app.on_locked();
            app.screen = Screen::Unlock;
            Task::none()
        }
        Message::OpenChangePass => {
            app.change_pass_open = true;
            app.error = None;
            Task::none()
        }
        Message::ToggleClients | Message::OpenClients => {
            app.show_clients = true;
            app.clients_error = None;
            Task::none()
        }
        Message::CloseClients => {
            app.show_clients = false;
            app.clients_error = None;
            Task::none()
        }
        Message::ToggleAddVault => {
            app.show_add_vault = !app.show_add_vault;
            if !app.show_add_vault {
                app.new_vault_name.clear();
            }
            Task::none()
        }
        Message::SelectAllVaults => {
            if let Some(s) = app.session.as_mut() {
                s.selected_vault = None;
                s.clear_reveal();
            }
            Task::none()
        }
        Message::SelectVault(id) => {
            if let Some(s) = app.session.as_mut() {
                s.selected_vault = Some(id);
                s.clear_reveal();
            }
            Task::none()
        }
        Message::SelectAllCategories => {
            if let Some(s) = app.session.as_mut() {
                s.selected_category = None;
                s.clear_reveal();
            }
            Task::none()
        }
        Message::SelectCategory(c) => {
            if let Some(s) = app.session.as_mut() {
                s.selected_category = Some(c);
                s.clear_reveal();
            }
            Task::none()
        }
        Message::AddVault => {
            let name = app.new_vault_name.clone();
            if let Some(s) = app.session.as_mut() {
                match s.add_vault(&name) {
                    Ok(()) => {
                        app.new_vault_name.clear();
                        app.show_add_vault = false;
                        app.error = None;
                    }
                    Err(e) => app.error = Some(App::map_err(e)),
                }
            }
            Task::none()
        }
        Message::BeginRenameVault(vid) => {
            let name = app
                .session
                .as_ref()
                .and_then(|s| s.unlocked.as_ref())
                .and_then(|u| u.profile.vaults.iter().find(|v| v.id == vid))
                .map(|v| v.name.clone())
                .unwrap_or_default();
            app.rename_vault_id = Some(vid);
            app.rename_vault_name = name;
            Task::none()
        }
        Message::ConfirmDeleteVault(vid) => {
            app.confirm_delete_vault = Some(vid);
            Task::none()
        }
        Message::DeleteVaultConfirmed => {
            if let Some(vid) = app.confirm_delete_vault.take() {
                if let Some(s) = app.session.as_mut() {
                    match s.delete_vault(vid) {
                        Ok(()) => app.error = None,
                        Err(e) => app.error = Some(App::map_err(e)),
                    }
                }
            }
            Task::none()
        }
        Message::DeleteVaultCancel => {
            app.confirm_delete_vault = None;
            Task::none()
        }
        Message::RenameVaultName(n) => {
            app.rename_vault_name = n;
            Task::none()
        }
        Message::RenameVaultSave => {
            if let Some(vid) = app.rename_vault_id {
                let name = app.rename_vault_name.clone();
                if let Some(s) = app.session.as_mut() {
                    match s.rename_vault(vid, &name) {
                        Ok(()) => {
                            app.error = None;
                            app.rename_vault_id = None;
                        }
                        Err(e) => app.error = Some(App::map_err(e)),
                    }
                }
            }
            Task::none()
        }
        Message::RenameVaultCancel => {
            app.rename_vault_id = None;
            Task::none()
        }
        Message::NewItem => new_item(app),
        Message::SelectItem(id) => {
            if let Some(s) = app.session.as_mut() {
                s.selected_item = Some(id);
                s.clear_reveal();
            }
            app.draft = None;
            Task::none()
        }
        Message::RequestDeleteItem(id) => {
            app.confirm_delete_item = Some(id);
            Task::none()
        }
        Message::DeleteItemCancel => {
            app.confirm_delete_item = None;
            Task::none()
        }
        Message::DeleteItemConfirmed => {
            if let Some(iid) = app.confirm_delete_item.take() {
                if let Some(s) = app.session.as_mut() {
                    match s.delete_item(iid) {
                        Ok(()) => {
                            app.error = None;
                            app.draft = None;
                        }
                        Err(e) => app.error = Some(App::map_err(e)),
                    }
                }
            }
            Task::none()
        }
        Message::MoveItem(id) => {
            app.move_item_id = Some(id);
            Task::none()
        }
        Message::MoveItemTo(vid) => {
            if let Some(iid) = app.move_item_id {
                if let Some(s) = app.session.as_mut() {
                    match s.move_item(iid, vid) {
                        Ok(()) => app.error = None,
                        Err(e) => app.error = Some(App::map_err(e)),
                    }
                }
                app.move_item_id = None;
            }
            Task::none()
        }
        Message::MoveItemCancel => {
            app.move_item_id = None;
            Task::none()
        }
        Message::EditItem(item_id) => start_edit(app, item_id),
        Message::HideReveal => {
            if let Some(s) = app.session.as_mut() {
                s.clear_reveal();
            }
            Task::none()
        }
        Message::RevealField(fid) => {
            let clocks = crate::session::Clocks::now();
            if let Some(draft) = app.draft.as_ref() {
                let item_id = draft.item.id;
                if let Some(s) = app.session.as_mut() {
                    s.start_reveal(item_id, fid, clocks);
                }
            } else if let Some(s) = app.session.as_mut() {
                if let Some(item_id) = s.selected_item {
                    s.start_reveal(item_id, fid, clocks);
                }
            }
            Task::none()
        }
        Message::EditorTitle(t) => {
            if let Some(d) = app.draft.as_mut() {
                d.item.title = t;
            }
            Task::none()
        }
        Message::EditorField { idx, value } => {
            if let Some(d) = app.draft.as_mut() {
                if let Some(f) = d.item.fields.get_mut(idx) {
                    f.value = SecretString::new(value);
                }
            }
            Task::none()
        }
        Message::EditorSecretField { idx, value } => {
            if let Some(d) = app.draft.as_mut() {
                if let Some(f) = d.item.fields.get_mut(idx) {
                    f.value = SecretString::new(value);
                }
            }
            Task::none()
        }
        Message::EditorStartSecretEdit(id) => {
            if let Some(d) = app.draft.as_mut() {
                if !d.editing_secret.contains(&id) {
                    d.editing_secret.push(id);
                }
            }
            if let Some(s) = app.session.as_mut() {
                s.clear_reveal();
            }
            Task::none()
        }
        Message::EditorStopSecretEdit(id) => {
            if let Some(d) = app.draft.as_mut() {
                d.editing_secret.retain(|x| *x != id);
            }
            Task::none()
        }
        Message::EditorPasteField(idx) => {
            paste_field(app, idx);
            Task::none()
        }
        Message::EditorRemoveField(fid) => {
            if let Some(d) = app.draft.as_mut() {
                let _ = remove_custom_field(&mut d.item, fid);
            }
            Task::none()
        }
        Message::EditorCustomLabel(l) => {
            if let Some(d) = app.draft.as_mut() {
                d.new_custom_label = l;
            }
            Task::none()
        }
        Message::EditorCustomKind(k) => {
            if let Some(d) = app.draft.as_mut() {
                d.new_custom_kind = k;
            }
            Task::none()
        }
        Message::EditorAddCustomField => {
            if let Some(d) = app.draft.as_mut() {
                let label = d.new_custom_label.clone();
                let kind = d.new_custom_kind;
                match ensure_custom_field(&mut d.item, &label, kind) {
                    Ok(()) => d.new_custom_label.clear(),
                    Err(e) => app.error = Some(e.to_string()),
                }
            }
            Task::none()
        }
        Message::EditorSave => {
            editor_save(app);
            Task::none()
        }
        Message::EditorCancel => {
            app.draft = None;
            if let Some(s) = app.session.as_mut() {
                s.clear_reveal();
            }
            Task::none()
        }
        Message::CopyFieldRef(r) => {
            if let Err(e) = super::widgets::copy_text_to_clipboard(&r) {
                app.error = Some(e);
            } else if let Some(s) = app.session.as_mut() {
                s.status = Some("Copied field ref (not a secret)".into());
            }
            Task::none()
        }
        Message::CopyClientSecret => {
            if let Some(sec) = &app.last_client_secret {
                let _ = super::widgets::copy_text_to_clipboard(sec);
            }
            Task::none()
        }
        Message::DismissClientSecret => {
            app.dismiss_client_secret();
            Task::none()
        }
        Message::ClientName(n) => {
            app.new_client_name = n;
            Task::none()
        }
        Message::ClientPath(p) => {
            app.new_client_path = p;
            Task::none()
        }
        Message::RegisterClient => {
            register_client(app);
            Task::none()
        }
        Message::ClientToggle(id, en) => {
            if let Some(s) = app.session.as_mut() {
                if let Err(e) = s.clients.set_enabled(id, en).and_then(|_| s.clients.save(&s.store)) {
                    app.clients_error = Some(e.to_string());
                }
            }
            Task::none()
        }
        Message::ClientRemove(id) => {
            if let Some(s) = app.session.as_mut() {
                if let Err(e) = s.clients.remove(id).and_then(|_| s.clients.save(&s.store)) {
                    app.clients_error = Some(e.to_string());
                }
            }
            Task::none()
        }
        Message::ApprovalDecision(req_id, decision) => {
            if let Some(b) = &app.broker {
                b.decide(req_id, decision);
            }
            Task::none()
        }
        Message::ListSplitChanged(w) => {
            app.list_split_width = w;
            Task::none()
        }
        Message::CustomFieldKindPick(k) => {
            if let Some(d) = app.draft.as_mut() {
                d.new_custom_kind = k;
            }
            Task::none()
        }
    }
}

fn do_unlock(app: &mut App) -> Task<Message> {
    let pass = Zeroizing::new(app.unlock_pass.as_bytes().to_vec());
    if let Some(session) = &mut app.session {
        match session.unlock(pass.as_ref()) {
            Ok(()) => {
                zeroize_string(&mut app.unlock_pass);
                app.error = None;
                app.screen = Screen::Main;
                app.broker_on_unlock();
            }
            Err(e) => app.error = Some(App::map_err(e)),
        }
    }
    Task::none()
}

fn new_item(app: &mut App) -> Task<Message> {
    let (category, vault_id, vault_count) = match app.session.as_ref() {
        Some(s) => (
            s.selected_category.unwrap_or(Category::Login),
            s.selected_vault,
            s.unlocked
                .as_ref()
                .map(|u| u.profile.vaults.len())
                .unwrap_or(0),
        ),
        None => return Task::none(),
    };
    let vault_id = match vault_id {
        Some(v) => Some(v),
        None if vault_count == 1 => app
            .session
            .as_ref()
            .and_then(|s| s.unlocked.as_ref())
            .map(|u| u.profile.vaults[0].id),
        None => {
            app.error = Some("Select a vault before creating an item".into());
            None
        }
    };
    if let Some(vault_id) = vault_id {
        match Session::new_item_template(category, "Untitled") {
            Ok(item) => {
                app.draft = Some(ItemDraft {
                    vault_id,
                    replace: None,
                    item,
                    editing_secret: Vec::new(),
                    new_custom_label: String::new(),
                    new_custom_kind: FieldKind::Text,
                });
                if let Some(s) = app.session.as_mut() {
                    s.clear_reveal();
                }
                app.error = None;
            }
            Err(e) => app.error = Some(App::map_err(e)),
        }
    }
    Task::none()
}

fn start_edit(app: &mut App, item_id: Uuid) -> Task<Message> {
    let Some((item, vault_id)) = app.session.as_ref().and_then(|session| {
        let unlocked = session.unlocked.as_ref()?;
        let (vi, ii) = unlocked.profile.find_item(item_id).ok()?;
        Some((
            unlocked.profile.vaults[vi].items[ii].clone(),
            unlocked.profile.vaults[vi].id,
        ))
    }) else {
        return Task::none();
    };
    app.draft = Some(ItemDraft {
        vault_id,
        replace: Some(item.id),
        item,
        editing_secret: Vec::new(),
        new_custom_label: String::new(),
        new_custom_kind: FieldKind::Text,
    });
    if let Some(s) = app.session.as_mut() {
        s.clear_reveal();
    }
    Task::none()
}

fn paste_field(app: &mut App, idx: usize) {
    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        Ok(text) => {
            if let Some(d) = app.draft.as_mut() {
                let kind = d.item.fields[idx].kind;
                match take_paste_text(text, kind) {
                    Ok(z) => {
                        d.item.fields[idx].value = SecretString::new(z.as_str().to_string());
                        app.error = None;
                    }
                    Err(_) => {
                        app.error = Some("Clipboard content could not be used".into());
                    }
                }
            }
        }
        Err(_) => app.error = Some("Clipboard content could not be used".into()),
    }
}

fn editor_save(app: &mut App) {
    if let Some(d) = app.draft.take() {
        if let Some(session) = app.session.as_mut() {
            match session.save_item(d.vault_id, d.item.clone(), d.replace) {
                Ok(()) => {
                    session.selected_item = Some(d.item.id);
                    app.error = None;
                    app.broker_refresh_profile();
                }
                Err(e) => {
                    app.error = Some(App::map_err(e));
                    app.draft = Some(d);
                }
            }
        }
    }
}

fn register_client(app: &mut App) {
    if let Some(s) = app.session.as_mut() {
        match s
            .clients
            .register(&app.new_client_name, &app.new_client_path)
        {
            Ok((id, secret)) => {
                if let Err(e) = s.clients.save(&s.store) {
                    app.clients_error = Some(e.to_string());
                } else {
                    app.new_client_name.clear();
                    app.new_client_path.clear();
                    app.clients_error = None;
                    s.status = Some(format!(
                        "Registered client {id} — copy secret now (not shown again)"
                    ));
                    app.last_client_secret = Some(secret);
                    if let Some(b) = &app.broker {
                        b.set_clients(s.clients.clone());
                    }
                }
            }
            Err(e) => app.clients_error = Some(e.to_string()),
        }
    }
}