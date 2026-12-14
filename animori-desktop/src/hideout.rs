//! One explicit press, one fixed chat command, no scan, clipboard, retry,
//! arbitrary chat macro or automatic trigger. The user opts in from Home.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
const COMMAND: &str = "/hideout";

fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
fn tap(vk: u16) -> [INPUT; 2] {
    [key(vk, 0, 0), key(vk, 0, KEYEVENTF_KEYUP)]
}
fn sequence() -> Vec<INPUT> {
    // Mirrors the established WPF behavior. Replace the party-chat prefix
    // (and any existing draft), then commit precisely once.
    let mut strokes = Vec::with_capacity(30);
    strokes.push(key(VK_CONTROL, 0, 0));
    strokes.push(key(VK_SHIFT, 0, 0));
    strokes.extend(tap(VK_RETURN));
    strokes.push(key(VK_SHIFT, 0, KEYEVENTF_KEYUP));
    strokes.push(key(VK_CONTROL, 0, KEYEVENTF_KEYUP));
    strokes.push(key(VK_CONTROL, 0, 0));
    strokes.extend(tap(b'A' as u16));
    strokes.push(key(VK_CONTROL, 0, KEYEVENTF_KEYUP));
    for c in COMMAND.encode_utf16() {
        strokes.push(key(0, c, KEYEVENTF_UNICODE));
        strokes.push(key(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    strokes.extend(tap(VK_RETURN));
    strokes
}
pub fn idle_modifiers(down: impl Fn(u16) -> bool) -> bool {
    ![VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(down)
}
pub fn send(check: impl Fn() -> bool) {
    if !check() {
        return;
    }
    let strokes = sequence();
    if !check() {
        return;
    }
    let size = std::mem::size_of::<INPUT>() as i32;
    let n = unsafe { SendInput(strokes.len() as u32, strokes.as_ptr(), size) };
    if n > 0 && n < strokes.len() as u32 {
        let cleanup = [
            key(VK_SHIFT, 0, KEYEVENTF_KEYUP),
            key(VK_CONTROL, 0, KEYEVENTF_KEYUP),
        ];
        unsafe { SendInput(cleanup.len() as u32, cleanup.as_ptr(), size) };
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_manual_function_unicode_and_one_submit() {
        let keys: Vec<KEYBDINPUT> = sequence()
            .into_iter()
            .map(|i| unsafe { i.Anonymous.ki })
            .collect();
        let cmd: Vec<u16> = keys
            .iter()
            .filter(|k| k.dwFlags == KEYEVENTF_UNICODE)
            .map(|k| k.wScan)
            .collect();
        assert_eq!(String::from_utf16_lossy(&cmd), COMMAND);
        assert_eq!(
            keys.iter()
                .filter(|k| k.wVk == VK_RETURN && k.dwFlags == 0)
                .count(),
            2
        );
        assert_eq!(keys[keys.len() - 2].wVk, VK_RETURN);
        assert_eq!(keys[keys.len() - 1].dwFlags, KEYEVENTF_KEYUP);
        assert!(!idle_modifiers(|k| k == VK_MENU || k == VK_RWIN));
        send(|| false); // hard gate exercises the no-input path
    }
}
