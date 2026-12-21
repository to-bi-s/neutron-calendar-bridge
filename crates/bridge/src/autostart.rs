//! "Open on startup" on Linux: an entry in ~/.config/autostart, which GNOME, KDE, Xfce and the rest follow. It names the
//! AppImage, or the launcher beside the program, and is written again when the app runs from somewhere else.
//!
//! Upstream: src/main/linux-autostart.ts.

use std::{fs, path::{Path, PathBuf}};

/// What a start by the system adds to the command (Linux and Windows), so that the app knows nobody opened it by hand
/// and keeps its window closed (2.0.0).
pub const AT_LOGIN: &str = "--at-login";

pub fn entry_file(config_dir: &Path) -> PathBuf {
    config_dir.join("autostart/neutron-calendar-bridge.desktop")
}

/// The program the entry starts.
pub fn launch_command(app_image: Option<&str>, program: &str, exists: impl Fn(&str) -> bool) -> String {
    if let Some(image) = app_image.filter(|image| !image.is_empty()) {
        return image.into();
    }
    let launcher = program.rsplit_once('/').map_or_else(|| "neutron-calendar-bridge".into(), |(dir, _)| format!("{dir}/neutron-calendar-bridge"));
    if launcher != program && exists(&launcher) { launcher } else { program.into() }
}

/// In double quotes, with the characters escaped that the Desktop Entry specification reserves inside them.
pub fn exec_value(command: &str) -> String {
    let mut out = String::from("\"");
    for c in command.chars() {
        if matches!(c, '\\' | '"' | '`' | '$') {
            out.push('\\');
        }
        out.push(c);
    }
    out + "\""
}

/// The entry's command: the program, and the word that says the system started it.
fn exec_line(command: &str) -> String {
    format!("{} {AT_LOGIN}", exec_value(command))
}

pub fn entry_text(command: &str, comment: &str) -> String {
    let comment = comment.split(['\r', '\n']).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    format!(
        "[Desktop Entry]\nType=Application\nName=Neutron Calendar Bridge\nComment={comment}\nExec={}\nIcon=neutron-calendar-bridge\nTerminal=false\nStartupNotify=false\nX-GNOME-Autostart-enabled=true\n",
        exec_line(command)
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Enabled,
    OtherApp,
    NotRegistered,
}

pub fn status(file: &Path, command: &str) -> Status {
    let Ok(text) = fs::read_to_string(file) else { return Status::NotRegistered };
    match text.lines().find_map(|line| line.strip_prefix("Exec=")) {
        Some(exec) if exec.trim() == exec_line(command) => Status::Enabled,
        _ => Status::OtherApp,
    }
}

pub fn write(file: &Path, command: &str, comment: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(file, entry_text(command, comment))?;
    crate::files::restrict(file, 0o644);
    Ok(())
}

pub fn remove(file: &Path) {
    let _ = fs::remove_file(file);
}
