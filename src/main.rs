#![cfg_attr(not(test), windows_subsystem = "windows")]

mod config;
mod cookies;
mod logo;
mod media;
mod paths;
mod process;
mod queue;
mod staging;
mod storage;
mod thumbs;
mod tools;
mod tray;
mod ui;
mod win;
mod ytdlp;

fn main() {
    if win::claim_single_instance() {
        ui::run();
    } else {
        win::show_running_instance();
    }
}
