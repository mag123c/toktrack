use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::widgets::recap::COMMAND;

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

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
            .filter(|path| regular_file_or_missing(path))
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
        self.open = self.save();
    }

    pub fn fold(&mut self) {
        self.open = false;
    }

    pub fn reopen(&mut self) {
        if self.shown && !self.hidden {
            self.open = true;
        }
    }

    pub fn hide(&mut self, year: i32) -> bool {
        self.year = Some(year);
        self.shown = true;
        self.hidden = true;
        self.open = false;
        self.save()
    }

    fn save(&self) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        let Some(parent) = path.parent() else {
            return false;
        };
        if fs::create_dir_all(parent).is_err() {
            return false;
        }
        if !regular_file_or_missing(path) {
            return false;
        }
        let saved = SavedPrompt {
            year: self.year.unwrap_or_default(),
            shown: self.shown,
            hidden: self.hidden,
        };
        let Ok(content) = toml::to_string(&saved) else {
            return false;
        };
        let temp = parent.join(format!(
            ".recap-prompt.{}.{}.tmp",
            std::process::id(),
            NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(&temp) else {
            return false;
        };
        let result = (|| -> io::Result<()> {
            file.write_all(content.as_bytes())?;
            file.sync_all()?;
            if !regular_file_or_missing(path) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "unsafe recap state path",
                ));
            }
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result.is_ok()
    }
}

fn regular_file_or_missing(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.file_type().is_file(),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

pub(super) fn copy_command() -> bool {
    copy_text(COMMAND)
}

pub(crate) fn copy_text(content: &str) -> bool {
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
            .is_some_and(|mut stdin| stdin.write_all(content.as_bytes()).is_ok());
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

    #[test]
    fn unwritable_marker_stays_a_footer_on_every_launch() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("not-a-directory");
        fs::write(&parent, "keep").unwrap();
        let path = parent.join("recap-prompt.toml");

        let mut first = RecapPrompt::load(Some(path.clone()));
        first.offer(2026);
        assert!(first.shown);
        assert!(!first.open);

        let mut second = RecapPrompt::load(Some(path));
        second.offer(2026);
        assert!(second.shown);
        assert!(!second.open);
        assert_eq!(fs::read_to_string(parent).unwrap(), "keep");
    }

    #[test]
    fn state_path_directory_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recap-prompt.toml");
        fs::create_dir(&path).unwrap();
        let mut prompt = RecapPrompt::load(Some(path.clone()));
        prompt.offer(2026);
        assert!(!prompt.open);
        assert!(!prompt.hide(2026));
        assert!(path.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn state_path_symlinks_are_not_followed_or_replaced() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::write(&target, "keep").unwrap();
        let path = dir.path().join("recap-prompt.toml");
        symlink(&target, &path).unwrap();
        let mut prompt = RecapPrompt::load(Some(path.clone()));
        prompt.offer(2026);
        assert!(!prompt.open);
        assert!(!prompt.hide(2026));
        assert!(fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "keep");

        fs::remove_file(&target).unwrap();
        let mut broken = RecapPrompt::load(Some(path.clone()));
        broken.offer(2026);
        assert!(!broken.open);
        assert!(fs::symlink_metadata(path).unwrap().file_type().is_symlink());
    }
}
