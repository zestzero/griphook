//! Griphook: local password manager + permissioned broker (P1a: clients + refs).

mod clients;
mod crypto;
mod model;
mod session;
mod store;
mod theme;
mod ui;

fn main() {
    if let Err(err) = store::disable_core_dumps() {
        eprintln!("{err}");
        std::process::exit(1);
    }
    if let Err(err) = ui::run() {
        eprintln!("Griphook failed to start: {err}");
        std::process::exit(1);
    }
}
