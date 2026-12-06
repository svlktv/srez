#![cfg_attr(not(windows), allow(dead_code))]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod audio;
mod capture;
mod config;
mod export;
#[cfg(windows)]
mod native;
mod palette;
mod scroll;
mod settings;
#[cfg(windows)]
mod snipping;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod updates;
#[cfg(windows)]
mod video;

fn main() {
    #[cfg(windows)]
    {
        let mut args = std::env::args_os().skip(1);
        if args.next().is_some_and(|mode| mode == "--apply-update") {
            let code = match (args.next(), args.next()) {
                (Some(digest), Some(pid)) => digest
                    .to_str()
                    .map_or(1, |digest| updates::apply(digest, &pid)),
                _ => 1,
            };
            std::process::exit(code);
        }
        if let Some(code) = std::env::args_os()
            .nth(1)
            .as_deref()
            .and_then(std::ffi::OsStr::to_str)
            .and_then(snipping::maintenance)
        {
            std::process::exit(code);
        }
        app::run();
    }
    #[cfg(not(windows))]
    {
        let mut args = std::env::args_os().skip(1);
        if args
            .next()
            .is_some_and(|argument| argument == "--settings-preview")
        {
            let Some(path) = args.next() else {
                eprintln!("missing preview path");
                std::process::exit(2);
            };
            if let Err(error) = settings::preview(std::path::Path::new(&path)) {
                eprintln!("{error}");
                std::process::exit(1);
            }
        } else {
            eprintln!("Срез запускается на Windows 11.");
        }
    }
}
