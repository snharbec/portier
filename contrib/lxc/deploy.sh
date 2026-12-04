#!/bin/sh
# Builds Portier inside its Proxmox container and restarts it there.
#
# Usage: contrib/lxc/deploy.sh [proxmox host] [container id]
#
# The web client is built here (it needs Node); the server is compiled in the container
# itself, so the binary is made for the container's system. The container has Rust (rustup)
# and the unit in contrib/lxc/portier.service installed as /etc/systemd/system/portier.service.
set -eu

HOST="${1:-root@192.168.178.139}"
CT="${2:-5160}"
cd "$(dirname "$0")/../.."

(cd web && npm run build)

echo "Copying the source to container $CT on $HOST"
COPYFILE_DISABLE=1 tar czf - --exclude=./target --exclude=./web/node_modules --exclude=./data \
	--exclude=./.git --exclude=./tui/target . |
	ssh "$HOST" "pct exec $CT -- bash -c 'rm -rf /root/portier-src && mkdir -p /root/portier-src && tar xzf - -C /root/portier-src 2>/dev/null'"

ssh "$HOST" "pct exec $CT -- bash -c '
	set -e
	cd /root/portier-src
	. /root/.cargo/env
	cargo build --release --bin portier
	install -m 755 target/release/portier /opt/portier/portier.new
	mv /opt/portier/portier.new /opt/portier/portier
	systemctl restart portier
	sleep 2
	systemctl is-active portier
'"
echo "Installed in container $CT and restarted portier."
