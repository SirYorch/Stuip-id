# STUIP-ID

STUIP-ID is a terminal P2P manager for creating and operating self-hosted game
servers. It runs on [Bare](https://bare.pears.com/) and connects peers through
Hyperswarm without accepting arbitrary remote shell commands.

The current implementation manages Minecraft servers on Linux. See
[`STUIP.md`](STUIP.md) for the commands and protocol workflow.

## Local development

Requirements: Node.js/npm for dependency installation, Bare for execution,
Bash, Java, `curl`, `jq`, and optionally `tmux` for Minecraft server sessions.

On CachyOS/Arch Linux:

```sh
sudo pacman -S --needed base-devel cmake ninja openssl curl jq jdk21-openjdk tmux
```

On Fedora/WSL:

```sh
sudo dnf install -y gcc-c++ cmake ninja-build openssl-devel curl jq tmux
```

```sh
npm ci
npm start -- my-private-room
```

Use the same private room name on the peers that should discover one another.
The room controls discovery and must be an unguessable shared secret. Generate
one instead of using a human-readable example:

```sh
openssl rand -hex 32
```

## Pear distribution (v3)

Pear v3 installs applications by their full, stable `pear://` key. Human-readable
aliases such as `pear://STUIP-ID` are no longer supported. The final command will
therefore have this form:

```sh
pear install pear://sj1448yk9p4wg9rzffabfyy9de3hhufepur1pek8pw4nk73gik7y
```

`STUIP-ID` is the installed executable and the z32 key identifies its permanent
release line.

Run it with the same high-entropy room on the authorized peers:

```sh
STUIP-ID <private-room>
```

Before creating a Minecraft server, read the
[Minecraft EULA](https://aka.ms/MinecraftEULA). If you accept it, launch the host
peer explicitly with:

```sh
STUIP_ACCEPT_MINECRAFT_EULA=TRUE STUIP-ID <private-room>
```

Before the first production release:

1. Run `npm test` and `npm run test:bare`.
2. Run `npm run release:build`.
3. Inspect with `pear stage --dry-run pear://sj1448yk9p4wg9rzffabfyy9de3hhufepur1pek8pw4nk73gik7y ./dist`.
4. Publish with `pear stage pear://sj1448yk9p4wg9rzffabfyy9de3hhufepur1pek8pw4nk73gik7y ./dist`.
5. Keep at least one trusted machine running `pear seed pear://sj1448yk9p4wg9rzffabfyy9de3hhufepur1pek8pw4nk73gik7y`.
6. Verify installation on a clean Linux x64 machine with the command above.

The Pear writer key lives in the local Pear data directory; it is not stored in
Git. Back up the CachyOS user data before moving release duties to another
machine. Losing it means the stable link can no longer be updated.

Minecraft and Forge JARs are not redistributed. STUIP-ID downloads a requested,
allowlisted template from Mojang or Forge on first use; Vanilla downloads are
checked against Mojang's published SHA-1.

Do not create a new key for every version. Increment `version`, publish to the
same release line, and keep it seeded so installed copies receive updates.

## Current platform scope

The manager invokes `mc-manager.sh` and Linux utilities, so the present release
target is Linux. Windows and macOS installers should not be advertised until the
server-management layer has platform-specific implementations.

## WSL availability

Hyperswarm handles peer discovery and NAT traversal, so STUIP-ID does not need an
HTTP server, domain, or router port-forward for its P2P control channel. WSL and
the Windows host must remain running for this machine to seed the release or host
a Minecraft server.

To keep the release downloadable, install the included user service:

```sh
mkdir -p ~/.config/systemd/user
cp deploy/stuip-id-seeder.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now stuip-id-seeder.service
```

If `systemctl --user` is unavailable in WSL, enable systemd in `/etc/wsl.conf`,
restart WSL from PowerShell with `wsl --shutdown`, and rerun the commands. A VPS
or GitHub-based Pear publishing is preferable when 24/7 availability is needed.
