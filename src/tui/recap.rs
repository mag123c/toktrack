use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::widgets::recap::COMMAND;

#[derive(Default, Deserialize, Serialize)]
struct SavedPrompt {
    year: i32,
    shown: bool,
    hidden: bool,
}

#[derive(Default)]
pub(super) struct RecapPrompt {
    pub year: Option<i32>,
    pub shown: bool,
    pub hidden: bool,
    pub open: bool,
    path: Option<PathBuf>,
}

impl RecapPrompt {
    pub fn load(path: Option<PathBuf>) -> Self {
        let saved = path
            .as_deref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|content| toml::from_str::<SavedPrompt>(&content).ok());
        Self {
            year: saved.as_ref().map(|state| state.year),
            shown: saved.as_ref().is_some_and(|state| state.shown),
            hidden: saved.as_ref().is_some_and(|state| state.hidden),
            open: false,
            path,
        }
    }

    pub fn offer(&mut self, year: i32) {
        if self.year != Some(year) {
            self.year = Some(year);
            self.shown = false;
            self.hidden = false;
            self.open = false;
        }
        if self.shown || self.hidden {
            return;
        }
        self.shown = true;
        self.open = true;
        self.save();
    }

    pub fn fold(&mut self) {
        self.open = false;
    }

    pub fn reopen(&mut self) {
        if self.shown && !self.hidden {
            self.open = true;
        }
    }

    pub fn hide(&mut self, year: i32) {
        self.year = Some(year);
        self.shown = true;
        self.hidden = true;
        self.open = false;
        self.save();
    }

    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let Some(parent) = path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let saved = SavedPrompt {
            year: self.year.unwrap_or_default(),
            shown: self.shown,
            hidden: self.hidden,
        };
        if let Ok(content) = toml::to_string(&saved) {
            let _ = fs::write(path, content);
        }
    }
}

pub(super) fn copy_command() -> bool {
    #[cfg(target_os = "macos")]
    let candidates: &[(&str, &[&str])] = &[("pbcopy", &[])];
    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &[&str])] = &[("clip.exe", &[])];
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];

    for (name, args) in candidates {
        let Ok(mut child) = Command::new(name)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        let written = child
            .stdin
            .take()
            .is_some_and(|mut stdin| stdin.write_all(COMMAND.as_bytes()).is_ok());
        if !written {
            let _ = child.kill();
            let _ = child.wait();
            continue;
        }
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        return true;
                    }
                    break;
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                Ok(None) if started.elapsed() < Duration::from_secs(2) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_offer_persists_and_next_launch_stays_folded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recap-prompt.toml");
        let mut first = RecapPrompt::load(Some(path.clone()));
        first.offer(2026);
        assert!(first.open);
        assert!(path.exists());

        let second = RecapPrompt::load(Some(path));
        assert!(second.shown);
        assert!(!second.open);
        assert!(!second.hidden);
    }

    #[test]
    fn hidden_year_stays_hidden_and_next_year_can_open() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recap-prompt.toml");
        let mut first = RecapPrompt::load(Some(path.clone()));
        first.offer(2026);
        first.hide(2026);

        let mut second = RecapPrompt::load(Some(path));
        second.offer(2026);
        assert!(second.hidden);
        assert!(!second.open);
        second.offer(2027);
        assert!(second.open);
    }

    #[test]
    fn folding_and_reopening_do_not_change_saved_preference() {
        let mut prompt = RecapPrompt::load(None);
        prompt.offer(2026);
        prompt.fold();
        assert!(prompt.shown);
        assert!(!prompt.open);
        prompt.reopen();
        assert!(prompt.open);
    }
}
