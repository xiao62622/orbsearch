use super::VpnStatus;
use ipnet::IpNet;
use std::{
    collections::HashSet,
    mem::size_of,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::PathBuf,
    process::Command,
    ptr, slice,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_NOT_CONNECTED, ERROR_OBJECT_ALREADY_EXISTS},
    NetworkManagement::{IpHelper::*, Ndis::NET_LUID_LH, Rras::*},
    Networking::WinSock::*,
    System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
    UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
};

const PROFILE: &str = "OrbSearch IKEv2";
const ROUTES: &str = include_str!("../../resources/vpn-routes.txt");
const MISSING_FAMILY: u32 = 50;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn windows_error(code: u32) -> String {
    format!(
        "Windows VPN：{}",
        std::io::Error::from_raw_os_error(code as i32)
    )
}

struct Session {
    handle: HRASCONN,
    luid: NET_LUID_LH,
    peer: IpAddr,
}

fn current_session() -> Result<Option<Session>, u32> {
    let entry = RASCONNW {
        dwSize: size_of::<RASCONNW>() as u32,
        ..Default::default()
    };
    let mut entries = vec![entry];
    let mut bytes = entry.dwSize;
    let mut count = 0;
    loop {
        let code = unsafe { RasEnumConnectionsW(entries.as_mut_ptr(), &mut bytes, &mut count) };
        if code == 0 {
            break;
        }
        if code != ERROR_BUFFER_TOO_SMALL {
            return Err(code);
        }
        entries.resize((bytes as usize).div_ceil(size_of::<RASCONNW>()), entry);
    }
    for item in entries.into_iter().take(count as usize) {
        let name = item.szEntryName;
        if !name.starts_with(&wide(PROFILE)) {
            continue;
        }
        let mut info = RASCONNSTATUSW {
            dwSize: size_of::<RASCONNSTATUSW>() as u32,
            ..Default::default()
        };
        let code = unsafe { RasGetConnectStatusW(item.hrasconn, &mut info) };
        if code != 0 {
            return Err(code);
        }
        if info.rasconnstate != RASCS_Connected {
            continue;
        }
        let remote = info.remoteEndPoint;
        let peer: IpAddr = match remote.dwType {
            kind if kind == RASTUNNELENDPOINT_IPv4 => unsafe {
                Ipv4Addr::from(remote.Anonymous.ipv4.S_un.S_addr.to_ne_bytes()).into()
            },
            kind if kind == RASTUNNELENDPOINT_IPv6 => unsafe {
                Ipv6Addr::from(remote.Anonymous.ipv6.u.Byte).into()
            },
            _ => return Err(ERROR_NOT_CONNECTED),
        };
        let mut luid = NET_LUID_LH::default();
        let code = unsafe { ConvertInterfaceAliasToLuid(name.as_ptr(), &mut luid) };
        if code != 0 {
            return Err(code);
        }
        return Ok(Some(Session {
            handle: item.hrasconn,
            luid,
            peer,
        }));
    }
    Ok(None)
}

fn internet_routes(peer: IpAddr) -> Vec<IpNet> {
    let mut result = Vec::new();
    for line in ROUTES.lines().filter(|s| !s.starts_with('#')) {
        let mut net: IpNet = line.parse().expect("valid bundled route");
        if !net.contains(&peer) {
            result.push(net);
            continue;
        }
        // Keep IKE traffic to the VPN gateway on its original path.
        while net.prefix_len() < net.max_prefix_len() {
            let mut halves = net.subnets(net.prefix_len() + 1).unwrap();
            let left = halves.next().unwrap();
            let right = halves.next().unwrap();
            let (inside, outside) = if left.contains(&peer) {
                (left, right)
            } else {
                (right, left)
            };
            result.push(outside);
            net = inside;
        }
    }
    result
}

fn sockaddr(ip: IpAddr) -> SOCKADDR_INET {
    match ip {
        IpAddr::V4(ip) => SOCKADDR_INET {
            Ipv4: SOCKADDR_IN {
                sin_family: AF_INET,
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(ip.octets()),
                    },
                },
                ..Default::default()
            },
        },
        IpAddr::V6(ip) => SOCKADDR_INET {
            Ipv6: SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                sin6_addr: IN6_ADDR {
                    u: IN6_ADDR_0 { Byte: ip.octets() },
                },
                ..Default::default()
            },
        },
    }
}

fn ip_of(addr: SOCKADDR_INET) -> Option<IpAddr> {
    unsafe {
        match addr.si_family {
            AF_INET => Some(Ipv4Addr::from(addr.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes()).into()),
            AF_INET6 => Some(Ipv6Addr::from(addr.Ipv6.sin6_addr.u.Byte).into()),
            _ => None,
        }
    }
}

struct Plan {
    routes: Vec<IpNet>,
    existing: HashSet<IpNet>,
}

fn route_plan(session: &Session) -> Result<Plan, u32> {
    let mut table = ptr::null_mut();
    let code = unsafe { GetIpForwardTable2(AF_UNSPEC, &mut table) };
    if code != 0 {
        return Err(code);
    }
    let mut existing = HashSet::new();
    let mut direct_default = [false; 2];
    let mut tunnel_address = [false; 2];
    unsafe {
        // Both Windows tables use a variable-length trailing array.
        let rows = slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        for row in rows {
            let prefix = row.DestinationPrefix;
            let Some(address) = ip_of(prefix.Prefix) else {
                continue;
            };
            let family = usize::from(address.is_ipv6());
            if row.InterfaceLuid.Value == session.luid.Value {
                if prefix.PrefixLength == 0 {
                    FreeMibTable(table.cast());
                    return Err(87); // A full-tunnel profile would also capture domestic traffic.
                }
                if let Ok(net) = IpNet::new(address, prefix.PrefixLength) {
                    existing.insert(net);
                }
            } else if prefix.PrefixLength == 0 {
                direct_default[family] = true;
            }
        }
        FreeMibTable(table.cast());
        let mut addresses = ptr::null_mut();
        let code = GetUnicastIpAddressTable(AF_UNSPEC, &mut addresses);
        if code != 0 {
            return Err(code);
        }
        for row in slice::from_raw_parts(
            (*addresses).Table.as_ptr(),
            (*addresses).NumEntries as usize,
        ) {
            if row.InterfaceLuid.Value != session.luid.Value {
                continue;
            }
            match ip_of(row.Address) {
                Some(IpAddr::V4(ip)) if !ip.is_link_local() && !ip.is_unspecified() => {
                    tunnel_address[0] = true
                }
                Some(IpAddr::V6(ip)) if !ip.is_unicast_link_local() && !ip.is_unspecified() => {
                    tunnel_address[1] = true
                }
                _ => {}
            }
        }
        FreeMibTable(addresses.cast());
    }
    if tunnel_address == [false; 2] || (0..2).any(|i| direct_default[i] && !tunnel_address[i]) {
        return Err(MISSING_FAMILY);
    }
    let routes = internet_routes(session.peer)
        .into_iter()
        .filter(|net| tunnel_address[usize::from(net.addr().is_ipv6())])
        .collect();
    Ok(Plan { routes, existing })
}

pub(super) fn apply() -> Result<(), u32> {
    let session = current_session()?.ok_or(ERROR_NOT_CONNECTED)?;
    let plan = route_plan(&session)?;
    let mut created = Vec::new();
    for net in plan.routes {
        if plan.existing.contains(&net) {
            continue;
        }
        let mut row = MIB_IPFORWARD_ROW2::default();
        unsafe { InitializeIpForwardEntry(&mut row) };
        row.InterfaceLuid = session.luid;
        row.DestinationPrefix.Prefix = sockaddr(net.addr());
        row.DestinationPrefix.PrefixLength = net.prefix_len();
        row.SitePrefixLength = 0;
        row.NextHop = sockaddr(if net.addr().is_ipv4() {
            Ipv4Addr::UNSPECIFIED.into()
        } else {
            Ipv6Addr::UNSPECIFIED.into()
        });
        row.Metric = 1;
        let code = unsafe { CreateIpForwardEntry2(&row) };
        if code == 0 {
            created.push(row);
        } else if code != ERROR_OBJECT_ALREADY_EXISTS {
            for previous in created.iter().rev() {
                unsafe { DeleteIpForwardEntry2(previous) };
            }
            return Err(code);
        }
    }
    Ok(())
}

pub(super) fn status() -> Result<VpnStatus, String> {
    let session = current_session().map_err(windows_error)?;
    let ready = match &session {
        Some(session) => {
            route_plan(session).is_ok_and(|p| p.routes.iter().all(|net| p.existing.contains(net)))
        }
        None => false,
    };
    Ok(VpnStatus {
        available: true,
        connected: session.is_some(),
        ready,
    })
}

fn enable_routes() -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let path: Vec<u16> = executable
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let verb = wide("runas");
    let args = wide("--apply-vpn-routes");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.as_ptr(),
        lpFile: path.as_ptr(),
        lpParameters: args.as_ptr(),
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        match code {
            0 => Ok(()),
            MISSING_FAMILY => {
                Err("VPN 需要支持当前网络使用的 IP 版本，请检查服务器的 IPv4 和 IPv6 配置。".into())
            }
            _ => Err(windows_error(code)),
        }
    }
}

fn ensure_profile(server: &str) -> Result<(), String> {
    let server = server.trim();
    if server.len() > 253 || (!server.is_empty() && !valid_server(server)) {
        return Err("请输入 IKEv2 服务器域名或 IP 地址。".into());
    }
    let script = include_str!("profile.ps1");
    let powershell =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("找不到 Windows 系统目录。")?)
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let output = Command::new(powershell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x08000000)
        .env("ORB_VPN_SERVER", server)
        .env("ORB_VPN_NAME", PROFILE)
        .output()
        .map_err(|e| e.to_string())?;
    match output.status.code() {
        Some(0) => Ok(()),
        Some(2) => Err("首次连接需要填写 VPN 服务提供方的 IKEv2 服务器地址。".into()),
        Some(3) => Err("Windows 中的 OrbSearch IKEv2 配置与输入不一致，请在系统 VPN 设置中核对服务器和拆分隧道。".into()),
        _ => Err("Windows 未能读取或创建 VPN 配置，请检查系统 VPN 设置。".into()),
    }
}

fn valid_server(server: &str) -> bool {
    server.parse::<IpAddr>().is_ok()
        || server.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn hang_up(session: &Session) -> Result<(), String> {
    let code = unsafe { RasHangUpW(session.handle) };
    if code != 0 {
        return Err(windows_error(code));
    }
    for _ in 0..100 {
        if current_session().map_err(windows_error)?.is_none() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("Windows 正在断开 VPN，请稍后刷新。".into())
}

pub(super) fn set_connection(connect: bool, server: &str) -> Result<VpnStatus, String> {
    let previous = current_session().map_err(windows_error)?;
    if !connect {
        if let Some(session) = previous {
            hang_up(&session)?;
        }
        return status();
    }
    ensure_profile(server)?;
    if previous.is_none() {
        let mut dialog = RASDIALDLG {
            dwSize: size_of::<RASDIALDLG>() as u32,
            ..Default::default()
        };
        if unsafe {
            RasDialDlgW(
                ptr::null(),
                wide(PROFILE).as_ptr(),
                ptr::null(),
                &mut dialog,
            )
        } == 0
        {
            return Err(if dialog.dwError == 0 {
                "已取消 VPN 连接。".into()
            } else {
                windows_error(dialog.dwError)
            });
        }
    }
    let result = enable_routes().and_then(|_| {
        let state = status()?;
        if state.ready {
            Ok(state)
        } else {
            Err("分流路由未全部生效，请重新连接。".into())
        }
    });
    if result.is_err() && previous.is_none() {
        if let Some(session) = current_session().map_err(windows_error)? {
            hang_up(&session)?;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_routes_cover_foreign_destinations_and_leave_cn_and_local_direct() {
        let routes = internet_routes("8.8.8.8".parse().unwrap());
        for (ip, tunneled) in [
            ("223.5.5.5", false),
            ("114.114.114.114", false),
            ("2400:3200::1", false),
            ("192.168.1.5", false),
            ("127.0.0.1", false),
            ("fc00::1", false),
            ("1.1.1.1", true),
            ("8.8.4.4", true),
            ("2606:4700:4700::1111", true),
            ("8.8.8.8", false),
            ("8.8.8.7", true),
            ("8.8.8.9", true),
        ] {
            let addr: IpAddr = ip.parse().unwrap();
            assert_eq!(
                routes.iter().any(|net| net.contains(&addr)),
                tunneled,
                "{ip}"
            );
        }
    }

    #[test]
    fn ipv6_vpn_endpoint_keeps_its_direct_route() {
        let peer: IpAddr = "2606:4700:4700::1111".parse().unwrap();
        let adjacent: IpAddr = "2606:4700:4700::1110".parse().unwrap();
        let routes = internet_routes(peer);
        assert!(!routes.iter().any(|net| net.contains(&peer)));
        assert!(routes.iter().any(|net| net.contains(&adjacent)));
    }
}
