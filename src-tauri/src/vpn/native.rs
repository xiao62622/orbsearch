use super::VpnStatus;
use std::{env, thread, time::Duration};
use windows::{
    core::{Interface, HSTRING},
    Networking::Vpn::{
        VpnAppId, VpnAppIdType, VpnAuthenticationMethod, VpnManagementAgent,
        VpnManagementConnectionStatus, VpnManagementErrorStatus, VpnNativeProfile,
        VpnNativeProtocolType, VpnRoutingPolicyType, VpnTrafficFilter,
    },
};

const PROFILE: &str = "OrbSearch IKEv2 App";

fn windows_error(context: &str, error: impl std::fmt::Display) -> String {
    format!("Windows 原生 VPN {context}失败：{error}")
}

fn management_status(context: &str, status: VpnManagementErrorStatus) -> Result<(), String> {
    if status == VpnManagementErrorStatus::Ok {
        return Ok(());
    }
    Err(format!(
        "Windows 原生 VPN {context}失败，状态码 {}。",
        status.0
    ))
}

fn executable_path() -> Result<String, String> {
    env::current_exe()
        .map_err(|error| windows_error("无法获取应用路径", error))
        .and_then(|path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| "Windows 原生 VPN 无法处理非 Unicode 应用路径。".into())
        })
}

fn valid_server(server: &str) -> bool {
    server.parse::<std::net::IpAddr>().is_ok()
        || server.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn profile_for_server(server: &str) -> Result<VpnNativeProfile, String> {
    let server = server.trim();
    if server.is_empty() || !valid_server(server) || server.len() > 253 {
        return Err("请输入 IKEv2 服务器域名或 IP 地址。".into());
    }

    let profile = VpnNativeProfile::new().map_err(|error| windows_error("配置文件创建", error))?;
    profile
        .SetProfileName(&HSTRING::from(PROFILE))
        .map_err(|error| windows_error("配置文件命名", error))?;
    profile
        .SetNativeProtocolType(VpnNativeProtocolType::IpsecIkev2)
        .map_err(|error| windows_error("设置 IKEv2 协议", error))?;
    profile
        .SetUserAuthenticationMethod(VpnAuthenticationMethod::Eap)
        .map_err(|error| windows_error("设置用户认证方式", error))?;
    profile
        .SetTunnelAuthenticationMethod(VpnAuthenticationMethod::Eap)
        .map_err(|error| windows_error("设置隧道认证方式", error))?;
    profile
        .SetRoutingPolicyType(VpnRoutingPolicyType::SplitRouting)
        .map_err(|error| windows_error("设置分流策略", error))?;
    profile
        .SetRememberCredentials(true)
        .map_err(|error| windows_error("设置凭据策略", error))?;
    profile
        .SetRequireVpnClientAppUI(false)
        .map_err(|error| windows_error("设置认证界面", error))?;

    let servers = profile
        .Servers()
        .map_err(|error| windows_error("读取服务器列表", error))?;
    servers
        .Append(&HSTRING::from(server))
        .map_err(|error| windows_error("写入服务器地址", error))?;

    let executable = executable_path()?;
    let app_id = VpnAppId::Create(VpnAppIdType::FilePath, &HSTRING::from(executable))
        .map_err(|error| windows_error("创建应用标识", error))?;
    let traffic_filter = VpnTrafficFilter::Create(&app_id)
        .map_err(|error| windows_error("创建应用流量过滤器", error))?;
    traffic_filter
        .SetRoutingPolicyType(VpnRoutingPolicyType::SplitRouting)
        .map_err(|error| windows_error("设置应用流量策略", error))?;
    profile
        .TrafficFilters()
        .map_err(|error| windows_error("读取流量过滤器", error))?
        .Append(&traffic_filter)
        .map_err(|error| windows_error("绑定应用流量过滤器", error))?;

    Ok(profile)
}

fn profiles() -> Result<
    (
        VpnManagementAgent,
        Option<windows::Networking::Vpn::IVpnProfile>,
    ),
    String,
> {
    let agent = VpnManagementAgent::new().map_err(|error| windows_error("管理器初始化", error))?;
    let view = agent
        .GetProfilesAsync()
        .map_err(|error| windows_error("读取配置文件", error))?
        .join()
        .map_err(|error| windows_error("读取配置文件", error))?;
    let mut found = None;
    for index in 0..view
        .Size()
        .map_err(|error| windows_error("读取配置文件数量", error))?
    {
        let profile = view
            .GetAt(index)
            .map_err(|error| windows_error("读取配置文件", error))?;
        if profile
            .ProfileName()
            .map_err(|error| windows_error("读取配置文件名称", error))?
            .to_string_lossy()
            == PROFILE
        {
            found = Some(profile);
            break;
        }
    }
    Ok((agent, found))
}

fn existing_server(profile: &windows::Networking::Vpn::IVpnProfile) -> Result<String, String> {
    let native: VpnNativeProfile = profile
        .cast()
        .map_err(|error| windows_error("读取原生配置文件", error))?;
    let servers = native
        .Servers()
        .map_err(|error| windows_error("读取服务器地址", error))?;
    if servers
        .Size()
        .map_err(|error| windows_error("读取服务器地址数量", error))?
        == 0
    {
        return Err("原生 VPN 配置中没有服务器地址。".into());
    }
    servers
        .GetAt(0)
        .map(|server| server.to_string_lossy())
        .map_err(|error| windows_error("读取服务器地址", error))
}

fn configure(
    server: &str,
) -> Result<(VpnManagementAgent, windows::Networking::Vpn::IVpnProfile), String> {
    let (agent, existing) = profiles()?;
    let server = if server.trim().is_empty() {
        existing
            .as_ref()
            .ok_or_else(|| "首次连接需要填写 VPN 服务提供方的 IKEv2 服务器地址。".to_string())
            .and_then(existing_server)?
    } else {
        server.trim().to_owned()
    };
    let profile = profile_for_server(&server)?;
    let status = if existing.is_some() {
        agent
            .UpdateProfileFromObjectAsync(&profile)
            .map_err(|error| windows_error("更新配置文件", error))?
            .join()
            .map_err(|error| windows_error("更新配置文件", error))?
    } else {
        agent
            .AddProfileFromObjectAsync(&profile)
            .map_err(|error| windows_error("添加配置文件", error))?
            .join()
            .map_err(|error| windows_error("添加配置文件", error))?
    };
    management_status("配置文件", status)?;
    let profile_interface = profile
        .cast()
        .map_err(|error| windows_error("转换配置文件接口", error))?;
    Ok((agent, profile_interface))
}

pub(super) fn status() -> Result<VpnStatus, String> {
    let (_agent, existing) = profiles()?;
    let Some(profile) = existing else {
        return Ok(VpnStatus {
            available: true,
            connected: false,
            ready: false,
        });
    };
    let native: VpnNativeProfile = profile
        .cast()
        .map_err(|error| windows_error("读取原生配置文件", error))?;
    let connected = native
        .ConnectionStatus()
        .map_err(|error| windows_error("读取连接状态", error))?
        == VpnManagementConnectionStatus::Connected;
    let ready = native
        .TrafficFilters()
        .map_err(|error| windows_error("读取应用过滤器", error))?
        .Size()
        .map_err(|error| windows_error("读取应用过滤器数量", error))?
        > 0;
    Ok(VpnStatus {
        available: true,
        connected,
        ready: connected && ready,
    })
}

pub(super) fn set_connection(connect: bool, server: &str) -> Result<VpnStatus, String> {
    if connect {
        let (agent, profile) = configure(server)?;
        let connection_status = agent
            .ConnectProfileAsync(&profile)
            .map_err(|error| windows_error("连接", error))?
            .join()
            .map_err(|error| windows_error("连接", error))?;
        management_status("连接", connection_status)?;
        for _ in 0..120 {
            let state = status()?;
            if state.connected {
                return Ok(state);
            }
            thread::sleep(Duration::from_millis(250));
        }
        return Err("Windows 原生 VPN 连接超时，请检查服务器、认证方式和网络。".into());
    } else {
        let (agent, existing) = profiles()?;
        if let Some(profile) = existing {
            let status = agent
                .DisconnectProfileAsync(&profile)
                .map_err(|error| windows_error("断开", error))?
                .join()
                .map_err(|error| windows_error("断开", error))?;
            management_status("断开", status)?;
        }
    }
    status()
}
