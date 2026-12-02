//! Raincheck UI entry point.
// Scaffold: many shared components are not used until the screens land.
// Integration removes this.
#![allow(dead_code)]

mod app;
mod backend;
mod components;
mod demo;
mod overlay;
mod screens;
mod state;
mod tauri;

fn main() {
    console_error_panic_hook::set_once();
    if overlay::is_overlay() {
        leptos::mount::mount_to_body(overlay::Overlay);
    } else {
        leptos::mount::mount_to_body(app::App);
    }
}
