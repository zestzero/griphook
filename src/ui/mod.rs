//! Trusted owner desktop UI (iced). No agent surfaces.

mod app;
mod approvals;
mod auth;
mod clients_panel;
mod dialogs;
mod editor;
mod item_view;
mod main_view;
mod message;
mod update;
mod widgets;

pub use app::App;

use iced::widget::stack;
use iced::{Element, Subscription, Task, Theme};
use iced::{Size, window};

use app::Screen;
use message::Message;

pub fn run() -> iced::Result {
    app::prime_boot_store();

    fn boot() -> (App, Task<Message>) {
        (App::boot(), Task::none())
    }

    iced::application(boot, update::update, view)
        .title("Griphook")
        .theme(|_: &App| crate::theme::griphook_theme())
        .subscription(subscription)
        .window(window::Settings {
            size: Size::new(1100.0, 720.0),
            min_size: Some(Size::new(900.0, 560.0)),
            ..Default::default()
        })
        .run()
}

fn view(app: &App) -> Element<'_, Message> {
    let base: Element<'_, Message> = match app.screen {
        Screen::Loading => auth::view_shell_loading(),
        Screen::Fatal => auth::view_shell_fatal(&app.fatal_msg),
        Screen::Setup => auth::view_setup(app),
        Screen::Unlock => auth::view_unlock(app),
        Screen::Main => main_view::view_main(app),
    };

    let mut layers = vec![base];

    if let Some(d) = dialogs::view_dialogs(app) {
        layers.push(d);
    }
    if let Some(c) = clients_panel::view_clients(app) {
        layers.push(c);
    }
    if let Some(a) = approvals::view_approvals(app) {
        layers.push(a);
    }

  if layers.len() == 1 {
        layers.into_iter().next().unwrap()
    } else {
        stack(layers).into()
    }
}

fn subscription(app: &App) -> Subscription<Message> {
    use iced::time;
    use std::time::Duration;

    let tick = time::every(app.next_tick_delay()).map(|_| Message::Tick);
    let win = window::events().map(|(_, evt)| Message::Window(evt));

    let poll = if app.broker_needs_poll() {
        time::every(Message::broker_poll_interval()).map(|_| Message::Tick)
    } else {
        Subscription::none()
    };

    Subscription::batch([tick, win, poll])
}
