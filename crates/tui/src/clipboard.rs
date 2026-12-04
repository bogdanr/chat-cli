//! Clipboard access that survives on Linux and over SSH.
//!
//! Two paths are used together:
//! - OSC 52, which asks the *terminal* to set the clipboard. Works over SSH,
//!   inside tmux (with passthrough) and on Wayland/X11 terminals that support it.
//! - A process-lifetime `arboard` handle. On X11/Wayland the owner of the
//!   selection must stay alive to serve paste requests, so dropping the handle
//!   right after `set_text` (the old behavior) made the text vanish.

use std::sync::Mutex;

static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

/// Copies `text`. Returns Ok when at least one path accepted it.
pub fn copy_text(text: &str) -> Result<(), String> {
    let osc = emit_osc52(text);
    let native = set_native(text);
    match (osc, native) {
        (_, Ok(())) | (true, _) => Ok(()),
        (false, Err(error)) => Err(error),
    }
}

fn set_native(text: &str) -> Result<(), String> {
    let mut guard = CLIPBOARD.lock().map_err(|_| "clipboard lock poisoned".to_owned())?;
    if guard.is_none() {
        *guard = Some(arboard::Clipboard::new().map_err(|error| error.to_string())?);
    }
    let result = guard
        .as_mut()
        .map(|clipboard| clipboard.set_text(text.to_owned()))
        .unwrap_or(Ok(()));
    if let Err(error) = result {
        // Drop a broken handle so the next copy reconnects.
        *guard = None;
        return Err(error.to_string());
    }
    Ok(())
}

#[cfg(not(test))]
fn emit_osc52(text: &str) -> bool {
    use std::io::Write;
    // Terminals commonly cap OSC 52 payloads around 100 KB.
    if text.len() > 74_000 {
        return false;
    }
    let osc = format!("\x1b]52;c;{}\x07", base64(text.as_bytes()));
    let payload = if std::env::var_os("TMUX").is_some() {
        format!("\x1bPtmux;{}\x1b\\", osc.replace('\x1b', "\x1b\x1b"))
    } else {
        osc
    };
    let mut out = std::io::stdout();
    out.write_all(payload.as_bytes()).and_then(|()| out.flush()).is_ok()
}

#[cfg(test)]
fn emit_osc52(_text: &str) -> bool {
    false
}

#[cfg_attr(test, allow(dead_code))]
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_reference_vectors() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
