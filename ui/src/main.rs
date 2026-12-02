//! Raincheck UI entry point.
// Scaffold: many shared components are not used until the screens land.
// Integration removes this.
#![allow(dead_code)]

mod app;
mod backend;
mod components;
mod demo;
mod screens;
mod state;
mod tauri;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
