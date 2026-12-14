#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod ui;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = linkcraft::mcp::run_cli(&args) {
        std::process::exit(code);
    }
    ui::run()
}
