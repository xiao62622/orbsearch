use serde::Serialize;
use std::sync::Mutex;

#[cfg(windows)]
mod native;
#[cfg(windows)]
#[allow(dead_code)]
mod windows;

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VpnStatus {
    available: bool,
    connected: bool,
    ready: bool,
}

static OPERATION: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn vpn_status() -> Result<VpnStatus, String> {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(native::status)
        .await
        .map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    Ok(VpnStatus::default())
}

#[tauri::command]
pub async fn set_vpn_connection(connect: bool, server: String) -> Result<VpnStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = OPERATION
            .try_lock()
            .map_err(|_| "正在处理另一次 VPN 操作。")?;
        #[cfg(windows)]
        return native::set_connection(connect, &server);
        #[cfg(not(windows))]
        {
            let _ = (server, connect);
            Err("此功能需要 Windows。".into())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

// The elevated process uses only the compiled-in routes and the active RAS session.
pub fn route_helper() -> Option<i32> {
    #[cfg(windows)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--apply-vpn-routes")) {
        return Some(windows::apply().map_or_else(|code| code as i32, |_| 0));
    }
    None
}
