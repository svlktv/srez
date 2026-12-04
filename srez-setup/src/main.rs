#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod design;
#[cfg(windows)]
mod installer;
#[cfg(windows)]
mod ui;

fn main() {
    #[cfg(windows)]
    ui::run();
    #[cfg(not(windows))]
    {
        let mut args = std::env::args_os().skip(1);
        if args.next().is_some_and(|argument| argument == "--preview") {
            let Some(path) = args.next() else {
                eprintln!("missing preview path");
                std::process::exit(2);
            };
            let state = args
                .next()
                .and_then(|mode| mode.into_string().ok())
                .unwrap_or_default();
            if let Err(error) = design::preview(std::path::Path::new(&path), &state) {
                eprintln!("{error}");
                std::process::exit(1);
            }
        } else {
            eprintln!("Установка доступна на Windows 11 x64");
        }
    }
}
