#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod ui;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = linkcraft::mcp::run_cli(&args) {
        std::process::exit(code);
    }
    ui::run()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    ui::run_web();
}
