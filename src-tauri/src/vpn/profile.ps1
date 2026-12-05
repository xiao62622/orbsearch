$ErrorActionPreference = 'Stop'
$name = $env:ORB_VPN_NAME
$server = $env:ORB_VPN_SERVER
$profile = Get-VpnConnection | Where-Object Name -eq $name
if ($profile) {
    if ($profile.TunnelType -ne 'Ikev2' -or !$profile.SplitTunneling) { exit 3 }
    if ($server -and $profile.ServerAddress -ne $server) {
        if ($profile.ConnectionStatus -eq 'Connected') { exit 3 }
        Set-VpnConnection -Name $name -ServerAddress $server -Force
    }
} else {
    if (!$server) { exit 2 }
    Add-VpnConnection -Name $name -ServerAddress $server -TunnelType Ikev2 -AuthenticationMethod Eap -EncryptionLevel Required -SplitTunneling -RememberCredential -Force
}
exit 0
