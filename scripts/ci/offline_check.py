"""Fail when an strace network log shows a connect to a non-local socket.

Local means: AF_UNIX, loopback IPv4 (127.0.0.0/8) or loopback IPv6 (::1).
Usage: offline_check.py STRACE_LOG
"""

import ipaddress
import re
import sys

CONNECT = re.compile(r"\bconnect\(\d+,\s*(?P<address>\{[^}]*\})")
FAMILY = re.compile(r"sa_family=(?P<family>AF_\w+)")
IPV4 = re.compile(r'sin_addr=inet_addr\("(?P<ip>[^"]+)"\)')
IPV6 = re.compile(r'inet_pton\(AF_INET6,\s*"(?P<ip>[^"]+)"')


def is_local(address):
    family = FAMILY.search(address)
    if family is None:
        return False
    if family["family"] == "AF_UNIX":
        return True
    if family["family"] == "AF_INET":
        match = IPV4.search(address)
    elif family["family"] == "AF_INET6":
        match = IPV6.search(address)
    else:
        return False
    return match is not None and ipaddress.ip_address(match["ip"]).is_loopback


def remote_connects(lines):
    found = []
    for line in lines:
        connect = CONNECT.search(line)
        if connect and not is_local(connect["address"]):
            found.append(line.rstrip())
    return found


def main(path):
    with open(path, encoding="utf-8", errors="replace") as handle:
        lines = handle.readlines()
    connects = sum(1 for line in lines if CONNECT.search(line))
    remote = remote_connects(lines)
    print(f"connect calls: {connects}; non-local: {len(remote)}")
    for line in remote:
        print(f"NON-LOCAL: {line}")
    return 1 if remote else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
