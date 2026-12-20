use std::io::ErrorKind;
use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "HUANHubLocal";

/// Synchronize the per-user Windows startup entry with the app setting.
pub fn sync(enabled: bool, start_minimized: bool) -> Result<(), String> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE | KEY_QUERY_VALUE)
        .map_err(|err| format!("无法打开当前用户启动项：{err}"))?;
    if enabled {
        let executable = std::env::current_exe()
            .map_err(|err| format!("无法确定程序路径：{err}"))?;
        let mut command = format!("\"{}\"", executable.to_string_lossy());
        if start_minimized {
            command.push_str(" --minimized");
        }
        key.set_value(VALUE_NAME, &command)
            .map_err(|err| format!("写入开机自启失败：{err}"))?;
    } else {
        match key.delete_value(VALUE_NAME) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(format!("移除开机自启失败：{err}")),
        }
    }
    Ok(())
}
