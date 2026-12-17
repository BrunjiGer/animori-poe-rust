//! A public session runs its normal window loop in a child of the installed
//! payload. No launcher dialog runs alongside that window. Only a successful
//! child exit with an exact request can start the original installed launcher.
use crate::{public_release, win};
use anyhow::{Context, Result, ensure};
use std::{
    cell::Cell,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
    System::Threading::CreateMutexW,
};
const HIDDEN: u32 = 0x08000000;
const START: &[u8] = b"AnimoriPoe/session/1";
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Update,
    Restore,
}
impl Action {
    fn switch(self) -> &'static str {
        match self {
            Self::Restore => "--rollback",
            Self::Update => "--check-updates",
        }
    }
}

thread_local! {
    static REQUEST: Cell<Option<Action>> = const { Cell::new(None) };
}
pub(crate) fn on_clean_exit(action: Action) {
    REQUEST.set(Some(action));
}

fn decode(success: bool, bytes: &[u8]) -> Result<Option<Action>> {
    ensure!(
        success,
        "The window did not close normally. No changes were made by the launcher."
    );
    match bytes {
        b"" => Ok(None),
        b"--rollback" => Ok(Some(Action::Restore)),
        b"--check-updates" => Ok(Some(Action::Update)),
        _ => anyhow::bail!("Unexpected session output. No maintenance action was taken."),
    }
}

fn launcher() -> Result<PathBuf> {
    public_release::installed_launcher()
        .context("Start Animori Poe from its verified installed launcher.")
}

// Keep duplicate shortcuts from starting another UI while an existing session
// is between the window closing and the launcher finishing its transaction.
struct Session(HANDLE);
impl Session {
    fn acquire() -> Result<Option<Self>> {
        let name: Vec<u16> = "Local\\AnimoriPoe.Public.Session"
            .encode_utf16()
            .chain([0])
            .collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        ensure!(!handle.is_null(), "Could not reserve the public session.");
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let guard = Session(handle);
        Ok((!already).then_some(guard))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub(crate) fn window() -> Result<()> {
    launcher()?;
    let mut start = [0u8; START.len()];
    std::io::stdin().read_exact(&mut start)?;
    ensure!(start == START, "Use the installed launcher.");
    win::run(None, false, true, None).map_err(anyhow::Error::msg)?;
    if let Some(request) = REQUEST.take() {
        let mut pipe = std::io::stdout().lock();
        pipe.write_all(request.switch().as_bytes())?;
        pipe.flush()?;
    }
    Ok(())
}

pub(crate) fn run() -> Result<()> {
    let original = launcher()?;
    let Some(guard) = Session::acquire()? else {
        return Ok(());
    };
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--public-window")
        .creation_flags(HIDDEN)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let sent = child
        .stdin
        .take()
        .context("Missing session pipe.")?
        .write_all(START);
    let output = child.wait_with_output()?;
    sent?;
    let Some(action) = decode(output.status.success(), &output.stdout)? else {
        return Ok(());
    };

    // Recheck enrollment after the UI closes. The launcher, including the
    // original .34 launcher on upgrades, owns confirmation and release state.
    ensure!(
        launcher()? == original,
        "The installed version changed. Reopen Animori Poe."
    );
    let result = Command::new(&original)
        .arg(action.switch())
        .creation_flags(HIDDEN)
        .status();
    // On cancel or failure, the launcher still verifies the current payload
    // before starting it. Never run a candidate executable directly.
    public_release::active(&public_release::home()?)?;
    drop(guard);
    Command::new(original).creation_flags(HIDDEN).spawn()?;
    result.context("Could not open the maintenance dialog.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_close_does_not_restart() {
        assert_eq!(decode(true, b"").unwrap(), None);
    }
    #[test]
    fn no_maintenance_after_failed_or_unrecognized_session() {
        for a in [Action::Update, Action::Restore] {
            assert!(decode(false, a.switch().as_bytes()).is_err());
            assert_eq!(decode(true, a.switch().as_bytes()).unwrap(), Some(a));
        }
        for invalid in [
            "--rollback\n",
            "--rollback --check-updates",
            "--public-run",
            "--install",
            "text",
        ] {
            assert!(decode(true, invalid.as_bytes()).is_err());
        }
    }
}
