//! Unlocked main shell.

use iced::widget::{column, container, row, scrollable, slider, space, text, Space};
use iced::{Element, Length};

use crate::model::Category;
use crate::theme;

use super::app::App;
use super::auth::view_change_pass;
use super::editor::view_editor;
use super::item_view::view_item;
use super::message::Message;
use super::widgets::plain_input;

pub fn view_main<'a>(app: &'a App) -> Element<'a, Message> {
    if app.session.as_ref().is_none_or(|s| s.unlocked.is_none()) {
        return column![theme::body("Locked")].into();
    }

    if app.change_pass_open {
        return theme::page_container(view_change_pass(app));
    }

    let status = app
        .session
        .as_ref()
        .and_then(|s| s.status.clone());
    let error = app.error.clone();

    let top = row![
        if let Some(err) = &error {
            theme::error_line(err.clone())
        } else if let Some(st) = &status {
            theme::warn_line(st.clone())
        } else {
            theme::meta("Local sealed vault")
        },
        space::horizontal(),
        theme::ghost_btn("Passphrase").on_press(Message::OpenChangePass),
        theme::ghost_btn("Clients").on_press(Message::OpenClients),
        theme::secondary_btn("Lock").on_press(Message::Lock),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center);

    let body = row![
        view_nav(app),
        Space::new().width(Length::Fixed(8.0)),
        view_list(app),
        Space::new().width(Length::Fixed(8.0)),
        view_detail(app),
    ]
    .spacing(0)
    .height(Length::Fill);

    theme::page_container(column![top, Space::new().height(Length::Fixed(8.0)), body].spacing(4))
}

fn view_nav<'a>(app: &'a App) -> Element<'a, Message> {
    let profile_vaults: Vec<_> = app
        .session
        .as_ref()
        .and_then(|s| s.unlocked.as_ref())
        .map(|u| {
            u.profile
                .vaults
                .iter()
                .map(|v| (v.id, v.name.clone(), v.items.len()))
                .collect()
        })
        .unwrap_or_default();

    let selected_vault = app.session.as_ref().and_then(|s| s.selected_vault);
    let selected_category = app.session.as_ref().and_then(|s| s.selected_category);

    let mut vaults_col = column![
        text("Griphook").size(18),
        Space::new().height(Length::Fixed(8.0)),
        theme::meta("Vaults"),
    ]
    .spacing(4);

    vaults_col = vaults_col.push(
        theme::nav_btn("All vaults", selected_vault.is_none()).on_press(Message::SelectAllVaults),
    );
    for (id, name, count) in &profile_vaults {
        let label = format!("{name} ({count})");
        let sel = selected_vault == Some(*id);
        vaults_col = vaults_col
            .push(theme::nav_btn(&label, sel).on_press(Message::SelectVault(*id)));
    }
    vaults_col = vaults_col.push(
        theme::ghost_btn("+ Vault").on_press(Message::ToggleAddVault),
    );

    if app.show_add_vault {
        vaults_col = vaults_col
            .push(plain_input(
                &app.new_vault_name,
                "Vault name",
                Message::NewVaultName,
            ))
            .push(
                row![
                    theme::primary_btn("Add").on_press(Message::AddVault),
                    theme::ghost_btn("Cancel").on_press(Message::ToggleAddVault),
                ]
                .spacing(8),
            );
    }

    if let Some(vid) = selected_vault {
        let rename_name = profile_vaults
            .iter()
            .find(|(id, _, _)| *id == vid)
            .map(|(_, n, _)| n.as_str())
            .unwrap_or("");
        vaults_col = vaults_col.push(
            row![
                theme::ghost_btn("Rename").on_press(Message::BeginRenameVault(vid)),
                theme::ghost_btn("Delete").on_press(Message::ConfirmDeleteVault(vid)),
            ]
            .spacing(8),
        );
        let _ = rename_name;
    }

    vaults_col = vaults_col
        .push(Space::new().height(Length::Fixed(16.0)))
        .push(theme::meta("Categories"));

    vaults_col = vaults_col.push(
        theme::nav_btn("All", selected_category.is_none()).on_press(Message::SelectAllCategories),
    );
    for c in Category::all() {
        let sel = selected_category == Some(c);
        vaults_col =
            vaults_col.push(theme::nav_btn(c.label(), sel).on_press(Message::SelectCategory(c)));
    }

    vaults_col = vaults_col
        .push(space::vertical())
        .push(
            theme::primary_btn_wide("New item")
                .on_press(Message::NewItem)
                .width(Length::Fill),
        );

    theme::nav_pane(scrollable(vaults_col.spacing(4).width(Length::Fill)))
}

fn view_list<'a>(app: &'a App) -> Element<'a, Message> {
    let hits = app
        .session
        .as_ref()
        .map(|s| s.search())
        .unwrap_or_default();
    let selected_item = app.session.as_ref().and_then(|s| s.selected_item);
    let query = app
        .session
        .as_ref()
        .map(|s| s.query.as_str())
        .unwrap_or("");

    let mut list_col = column![
        plain_input(query, "Search titles…", Message::QueryChanged),
        theme::meta(format!("{} items", hits.len())),
    ]
    .spacing(8)
    .width(Length::Fill);

    if hits.is_empty() {
        list_col = list_col
            .push(theme::body("No items"))
            .push(theme::meta(
                "Create one from New item, or change vault/category.",
            ));
    } else {
        for h in hits {
            let selected = selected_item == Some(h.item_id);
            let subtitle = format!(
                "{} · {} · {}",
                h.category.label(),
                h.vault_name,
                h.short_id
            );
            let title = h.title.clone();
            let row_content = column![
                text(title).size(14),
                theme::meta(subtitle),
            ]
            .spacing(2);
            let card = container(row_content)
                .padding(10)
                .width(Length::Fill)
                .style(move |_| iced::widget::container::Style {
                    background: Some(iced::Background::Color(if selected {
                        theme::ACCENT
                    } else {
                        iced::Color::TRANSPARENT
                    })),
                    border: iced::Border {
                        color: if selected {
                            theme::ACCENT_DEEP
                        } else {
                            theme::BORDER
                        },
                        width: if selected { 1.5 } else { 1.0 },
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                });
            list_col = list_col.push(
                iced::widget::button(card)
                    .width(Length::Fill)
                    .padding(0)
                    .style(|_, _| iced::widget::button::Style {
                        background: None,
                        border: iced::Border::default(),
                        ..Default::default()
                    })
                    .on_press(Message::SelectItem(h.item_id)),
            );
        }
    }

    let split_slider = slider(
        200.0..=500.0,
        app.list_split_width,
        Message::ListSplitChanged,
    )
    .width(Length::Fill);

    container(
        column![
            scrollable(list_col).height(Length::Fill),
            split_slider,
            theme::meta("List width"),
        ]
        .spacing(6)
        .height(Length::Fill),
    )
    .width(Length::Fixed(app.list_split_width))
    .height(Length::Fill)
    .into()
}

fn view_detail<'a>(app: &'a App) -> Element<'a, Message> {
    let content: Element<'a, Message> = if app.draft.is_some() {
        view_editor(app)
    } else if let Some(item_id) = app.session.as_ref().and_then(|s| s.selected_item) {
        view_item(app, item_id)
    } else {
        column![
            Space::new().height(Length::Fixed(24.0)),
            theme::section("Select an item"),
            theme::meta("Choose a row in the list. Secrets stay masked until Reveal."),
        ]
        .spacing(8)
        .into()
    };

    theme::detail_pane(scrollable(content))
}