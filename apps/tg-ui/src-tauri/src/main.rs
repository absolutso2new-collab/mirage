// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {info}\n{:?}", std::backtrace::Backtrace::capture());
        let _ = std::fs::write("mirage_crash.log", &msg);
        if let Ok(exe) = std::env::current_exe() {
            if let Some(p) = exe.parent() {
                let _ = std::fs::write(p.join("mirage_crash.log"), &msg);
            }
        }
    }));
    tg_ui::run();
}
