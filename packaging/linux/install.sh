#!/bin/sh
# zk-attendance-tool — Linux install helper (Phase 4 packaging).
#
# Installs the zk-api server (and the desktop GUI if present) from a
# release tarball or a cargo build, creates the zk-attendance system
# user, installs the systemd unit and the .desktop entry, and enables
# the service.
#
# Usage:
#   sudo ./install.sh [bin-dir]
# bin-dir defaults to the directory containing this script (release
# tarball layout), falling back to ../../target/release (repo checkout
# after `cargo build --release -p zk-api -p zk-app`).
#
# Before first start, edit /etc/systemd/system/zk-api.service and set
# ZK_ADMIN_USERNAME/ZK_ADMIN_PASSWORD for the first run (the service
# binds 0.0.0.0 and refuses to start until authentication is in
# force), or see docs/deployment.md.

set -eu

if [ "$(id -u)" -ne 0 ]; then
    echo "error: run as root (sudo ./install.sh)" >&2
    exit 1
fi

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BIN_DIR=${1:-}
if [ -z "$BIN_DIR" ]; then
    if [ -x "$SCRIPT_DIR/zk-api" ]; then
        BIN_DIR=$SCRIPT_DIR
    elif [ -x "$SCRIPT_DIR/../../zk-api" ]; then
        # Release tarball layout: binaries at the root, this script
        # under packaging/linux/.
        BIN_DIR="$SCRIPT_DIR/../.."
    elif [ -x "$SCRIPT_DIR/../../target/release/zk-api" ]; then
        BIN_DIR="$SCRIPT_DIR/../../target/release"
    else
        echo "error: zk-api binary not found; pass its directory: sudo ./install.sh <bin-dir>" >&2
        exit 1
    fi
fi

# Packaging files live next to this script in the tarball, or in
# packaging/linux/ in a repo checkout (same place).
PKG_DIR=$SCRIPT_DIR
if [ ! -f "$PKG_DIR/zk-api.service" ] && [ -f "$SCRIPT_DIR/packaging/linux/zk-api.service" ]; then
    PKG_DIR="$SCRIPT_DIR/packaging/linux"
fi

# 1. System user (no login, no home beyond the state directory).
if ! id zk-attendance >/dev/null 2>&1; then
    useradd --system --home-dir /var/lib/zk-attendance \
        --shell /usr/sbin/nologin zk-attendance
    echo "created system user zk-attendance"
fi

# 2. Binaries.
install -m 0755 "$BIN_DIR/zk-api" /usr/local/bin/zk-api
echo "installed /usr/local/bin/zk-api"
if [ -x "$BIN_DIR/zk-attendance-tool" ]; then
    install -m 0755 "$BIN_DIR/zk-attendance-tool" /usr/local/bin/zk-attendance-tool
    echo "installed /usr/local/bin/zk-attendance-tool (desktop GUI)"
fi

# 3. State directory (systemd StateDirectory also ensures this).
install -d -o zk-attendance -g zk-attendance -m 0750 /var/lib/zk-attendance

# 4. systemd unit + desktop entry.
install -m 0644 "$PKG_DIR/zk-api.service" /etc/systemd/system/zk-api.service
if [ -f "$PKG_DIR/zk-attendance-tool.desktop" ]; then
    install -m 0644 "$PKG_DIR/zk-attendance-tool.desktop" \
        /usr/share/applications/zk-attendance-tool.desktop
fi

systemctl daemon-reload
systemctl enable zk-api

echo
echo "Done. Next steps:"
echo "  1. First run only: edit /etc/systemd/system/zk-api.service and"
echo "     uncomment ZK_ADMIN_USERNAME/ZK_ADMIN_PASSWORD (strong password),"
echo "     then: sudo systemctl daemon-reload"
echo "  2. sudo systemctl start zk-api"
echo "  3. Open http://<this-host>:8787/ and log in; remove the"
echo "     ZK_ADMIN_* lines afterwards."
echo "  Logs: journalctl -u zk-api -f"
