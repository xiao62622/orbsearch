"""Build the Windows tunnel's CIDR list from an APNIC delegated statistics file."""
import ipaddress as ip
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
source = Path(sys.argv[1]).read_text(encoding="ascii").splitlines()
serial = next(line.split("|")[2] for line in source if line.startswith("2|apnic|"))
output = [
    "# APNIC delegated statistics " + serial,
    "# Source: https://ftp.apnic.net/apnic/stats/apnic/delegated-apnic-latest",
    "# Country codes identify resource allocation, not physical server location.",
    "# APNIC provides these reports without a warranty of accuracy or liability for loss.",
]
for family, space, local in [
    ("ipv4", "0.0.0.0/0", "0.0.0.0/8 10.0.0.0/8 100.64.0.0/10 127.0.0.0/8 169.254.0.0/16 172.16.0.0/12 192.0.0.0/24 192.0.2.0/24 192.88.99.0/24 192.168.0.0/16 198.18.0.0/15 198.51.100.0/24 203.0.113.0/24 224.0.0.0/3"),
    ("ipv6", "2000::/3", "2001:db8::/32 2002::/16 3fff::/20"),
]:
    records = [row.split("|") for row in source if row.startswith(f"apnic|CN|{family}|")]
    published = [row.split("|") for row in source if row.startswith(f"apnic|*|{family}|")]
    total = sum(line.startswith("apnic|") and line.split("|")[2] == family
                and not line.endswith("|summary") for line in source)
    if not records or int(published[0][4]) != total:
        raise ValueError("Incomplete APNIC statistics")
    excluded = list(map(ip.ip_network, local.split()))
    for _, _, _, start, value, _, status, *_ in records:
        if status not in {"allocated", "assigned"}:
            continue
        if family == "ipv4":
            first = ip.IPv4Address(start)
            excluded.extend(ip.summarize_address_range(first, first + int(value) - 1))
        else:
            excluded.append(ip.IPv6Network((start, int(value))))
    universe = ip.ip_network(space)
    first = int(universe.network_address)
    end = int(universe.broadcast_address)
    address = type(universe.network_address)
    for net in ip.collapse_addresses(excluded):
        if not net.subnet_of(universe):
            continue
        stop = int(net.network_address)
        if first < stop:
            output.extend(map(str, ip.summarize_address_range(address(first), address(stop - 1))))
        first = int(net.broadcast_address) + 1
    if first <= end:
        output.extend(map(str, ip.summarize_address_range(address(first), address(end))))
(ROOT / "src-tauri/resources/vpn-routes.txt").write_text("\n".join(output) + "\n", encoding="ascii")

