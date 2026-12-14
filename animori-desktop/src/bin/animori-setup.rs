#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[path = "../public_release.rs"]
mod public_release;
use anyhow::{Context, Result, ensure};
use public_release as release;
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_YESNO, MessageBoxW,
};

include!(concat!(env!("OUT_DIR"), "/setup_payload.rs"));

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn message(body: &str, style: u32) -> i32 {
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            w(body).as_ptr(),
            w("Animori Poe").as_ptr(),
            style,
        )
    }
}
fn ask(body: &str) -> bool {
    message(body, MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) == IDYES
}
fn tell(body: &str) {
    message(body, MB_ICONINFORMATION);
}
fn install_at(root: &Path, installer: &Path) -> Result<String> {
    let bytes = EMBEDDED_PAYLOAD.context("This source build is not a distributable setup.")?;
    let tag = option_env!("ANIMORI_RELEASE_TAG").context("Missing setup version.")?;
    let sha = option_env!("ANIMORI_EMBED_SHA256").context("Missing setup verification digest.")?;
    release::install(
        root,
        &release::Payload {
            tag: tag.into(),
            size: bytes.len(),
            sha256: sha.into(),
        },
        bytes,
        installer,
    )
}
fn start_menu(launcher: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, IPersistFile,
            },
            UI::Shell::{
                FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
            },
        },
        core::{Interface, PCWSTR},
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| -> Result<()> {
            let ptr = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)?;
            let folder = ptr.to_string();
            windows::Win32::System::Com::CoTaskMemFree(Some(ptr.as_ptr() as _));
            let folder = PathBuf::from(folder?);
            let link = folder.join("Animori Poe.lnk");
            if link.exists() {
                return Ok(());
            } // Do not replace a personal shortcut.
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let lp: Vec<u16> = launcher.as_os_str().encode_wide().chain([0]).collect();
            let dest: Vec<u16> = link.as_os_str().encode_wide().chain([0]).collect();
            shell.SetPath(PCWSTR(lp.as_ptr()))?;
            shell.SetDescription(windows::core::w!("Animori Poe public preview"))?;
            let info: IPersistFile = shell.cast()?;
            info.Save(PCWSTR(dest.as_ptr()), true)?;
            Ok(())
        })();
        CoUninitialize();
        result
    }
}
fn flow(quiet: bool) -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let root = release::home()?;
    let this = std::env::current_exe()?;
    let installed = release::same(&root.join(release::LAUNCHER), &this);
    match args.first().map(String::as_str) {
        Some("--proof-install") if quiet => {
            ensure!(!installed && args.len() == 1, "Invalid verification mode.");
            println!("{}", install_at(&root, &this)?);
        }
        Some("--proof-update") if quiet => {
            ensure!(installed && args.len() == 3, "Invalid verification mode.");
            let meta = std::fs::read(&args[1])?;
            let high = release::highest(&root)?;
            let u = release::revision_available(&meta, high)?
                .context("No newer approved test release.")?;
            println!("{}", release::apply(&root, &u, &std::fs::read(&args[2])?)?);
        }
        Some("--proof-rollback") if quiet => {
            ensure!(installed && args.len() == 1, "Invalid verification mode.");
            println!("{}", release::rollback(&root)?);
        }
        Some("--proof-active") if quiet => {
            ensure!(installed && args.len() == 1, "Invalid verification mode.");
            println!("{}", release::active(&root)?);
        }
        Some("--check-updates") if installed && args.len() == 1 => {
            let Some(u) = release::check(&root)? else {
                tell("No newer public preview was found. Nothing changed.");
                return Ok(());
            };
            if !ask(&format!(
                "Download and install {} from GitHub?\n\nGitHub's immutable release metadata and SHA-256 are checked. The publisher is not Windows code-signed. The update starts the next time you open Animori Poe after quitting its tray icon.",
                u.payload.tag
            )) {
                return Ok(());
            }
            let bytes = release::download(&u)?;
            let active = release::apply(&root, &u, &bytes)?;
            tell(&format!(
                "{active} is installed. When you're ready, exit Animori Poe from the tray and reopen it. Settings and your Farm Journal stay in place."
            ));
        }
        Some("--rollback") if installed && args.len() == 1 => {
            if ask(
                "Restore the previous verified Animori Poe preview? Settings and your Farm Journal will be kept.",
            ) {
                let tag = release::rollback(&root)?;
                tell(&format!(
                    "{tag} will run next time you exit and reopen Animori Poe."
                ));
            }
        }
        None if installed => release::launch(&root)?,
        None | Some("--no-shortcut") if args.len() <= 1 && !installed => {
            if !ask(
                "Install Animori Poe for this Windows user?\n\nThis is the public preview from GitHub. Windows may show an unknown-publisher warning because the setup is not Authenticode-signed. It does not start with Windows, change any game files, or install over the separate private preview.",
            ) {
                return Ok(());
            }
            let ver = install_at(&root, &this)?;
            let shortcut = args.is_empty() && start_menu(&root.join(release::LAUNCHER)).is_ok();
            let line = if shortcut {
                "Open it from the Start menu as Animori Poe.".into()
            } else {
                format!("Open it using {}.", root.join(release::LAUNCHER).display())
            };
            if ask(&format!(
                "Installed {ver}. {line}\n\nOpen Animori Poe now? Its icon appears in the notification area."
            )) {
                release::launch(&root)?;
            }
        }
        _ => anyhow::bail!("Unsupported setup action."),
    }
    Ok(())
}
fn main() {
    let quiet = cfg!(feature = "distribution-fixture")
        && std::env::args()
            .nth(1)
            .is_some_and(|s| s.starts_with("--proof-"))
        && std::env::var_os("ANIMORI_DISTRIBUTION_TEST").is_some_and(|s| s == "1");
    if let Err(e) = flow(quiet) {
        if quiet {
            eprintln!("{e:#}");
        } else {
            message(&e.to_string(), MB_ICONERROR);
        }
        std::process::exit(1);
    }
}
