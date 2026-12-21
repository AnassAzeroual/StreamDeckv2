//! Thin entry point for the native `StreamDeck` Server desktop app.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    streamdeck_server_app::launch()
}
