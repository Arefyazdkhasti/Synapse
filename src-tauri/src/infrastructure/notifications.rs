use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

#[cfg(target_os = "macos")]
extern "C" {
    fn synapse_send_macos_notification(
        title_utf8: *const std::os::raw::c_char,
        body_utf8: *const std::os::raw::c_char,
        err_buf: *mut std::os::raw::c_char,
        err_buf_len: usize,
    ) -> std::os::raw::c_int;
}

/// Sends a desktop notification cleanly, returning a human-readable channel description on success.
pub fn send_desktop_notification(app: &AppHandle, title: &str, body: &str) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let c_title = std::ffi::CString::new(title.replace('\0', " "))
            .unwrap_or_else(|_| std::ffi::CString::new("Synapse").unwrap());
        let c_body = std::ffi::CString::new(body.replace('\0', " "))
            .unwrap_or_else(|_| std::ffi::CString::new("").unwrap());
        let mut err_buf = vec![0u8; 512];

        let code = unsafe {
            synapse_send_macos_notification(
                c_title.as_ptr(),
                c_body.as_ptr(),
                err_buf.as_mut_ptr() as *mut std::os::raw::c_char,
                err_buf.len(),
            )
        };

        let err_msg = {
            let nul = err_buf.iter().position(|&b| b == 0).unwrap_or(err_buf.len());
            String::from_utf8_lossy(&err_buf[..nul]).trim().to_string()
        };

        match code {
            0 => return Ok("UNUserNotificationCenter (macOS)".to_string()),
            2 => {
                // Permission explicitly denied — try osascript fallback so user still sees alert,
                // while reporting exact cause if requested via test.
                if send_via_osascript(title, body).is_ok() {
                    return Ok("osascript fallback (System Settings permission for Synapse was denied)".to_string());
                }
                return Err(if err_msg.is_empty() {
                    "macOS notification permission for Synapse is disabled (System Settings -> Notifications).".to_string()
                } else {
                    format!("macOS notification permission denied: {err_msg}")
                });
            }
            1 | 3 => {
                // Not running inside a signed/bundled .app (e.g. `tauri dev`), or UNUserNotificationCenter error -> osascript fallback.
                if send_via_osascript(title, body).is_ok() {
                    return Ok("osascript notification".to_string());
                }
                if !err_msg.is_empty() {
                    return Err(err_msg);
                }
            }
            _ => {}
        }
    }

    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map(|_| "tauri-plugin-notification".to_string())
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn send_via_osascript(title: &str, body: &str) -> Result<(), String> {
    let status = std::process::Command::new("osascript")
        .args([
            "-e",
            "on run argv\ndisplay notification (item 1 of argv) with title (item 2 of argv) sound name \"Glass\"\nend run",
            body,
            title,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("osascript exited with {status}"))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::synapse_send_macos_notification;

    #[test]
    fn unbundled_test_process_safely_signals_fallback_without_crashing() {
        let c_title = std::ffi::CString::new("Synapse Test").unwrap();
        let c_body = std::ffi::CString::new("Safe test").unwrap();
        let mut buf = vec![0u8; 256];
        let code = unsafe {
            synapse_send_macos_notification(
                c_title.as_ptr(),
                c_body.as_ptr(),
                buf.as_mut_ptr() as *mut std::os::raw::c_char,
                buf.len(),
            )
        };
        assert_eq!(code, 1);
    }
}
