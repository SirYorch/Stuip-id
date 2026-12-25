# STUIP-ID

STUIP-ID is a terminal P2P manager for creating and operating self-hosted game
servers. The peer process runs on Node.js and connects peers through
Hyperswarm without accepting arbitrary remote shell commands.

The current implementation manages Minecraft servers on Linux. See
[`STUIP.md`](STUIP.md) for the commands and protocol workflow.

## Local development

Requirements: Node.js and npm, Rust (cargo), Bash, Java, `curl`, `jq`, and
optionally `tmux` for Minecraft server sessions.

On CachyOS/Arch Linux:

```sh
sudo pacman -S --needed base-devel cmake ninja openssl curl jq jdk21-openjdk tmux
```

On Fedora:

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

## Terminal UI (ratatui)

Run the TUI from the project directory. It starts `node peer.mjs` itself and
talks to it over stdin/stdout (JSON lines):

```sh
cargo run -- <private-room> [peer-name]
```

Environment overrides: `STUIP_PEER_CMD` (default `node`) and
`STUIP_PEER_SCRIPT` (default `peer.mjs`).

Layout: the logo is at the top; the command list is on the left; the server
block (room name, room ID, connected users) is top-right; the user block (name,
ID, peer) is bottom-right.

Controls:

| Key | Block selection (`BLOCKS`) | Inside a block (`INSIDE`) |
| --- | --- | --- |
| `h` / `l` | move to the command block / right column | — |
| `j` / `k` | move between blocks (Server ↔ User) | move through items |
| `Enter` | enter the block | run or open the selected item |
| `Esc` | — | step back: clears a search, removes the last chosen argument, returns to the command list, then to block selection |
| `/` | — | search inside the block; `n` / `N` jump to the next / previous match |
| `g` / `G` | — | first / last item |
| `q` | quit | — |

Commands are menus. `/stop` asks for a peer, then for one of that peer's
servers, then runs. `/peers`, `/tunnels` and `/list` show their results.
Edit your name in the user block and the room in the server block with `Enter`.

## Interactive commands

Start STUIP-ID on every authorized Linux machine with the same private room.
The machine that will create and run Minecraft servers must accept the EULA as
shown above. An optional second argument gives the peer a unique name, such as
`STUIP-ID <private-room> serverPrincipal`, which can then be used in commands.

Once the peers connect, use `/peers` to see their IDs and local
aliases (`peer1`, `peer2`, ...). A full peer ID, an unambiguous ID prefix, or an
alias can be used in the commands below.

### Peers and chat

```text
/peers
Hello, peers!
/quit
```

`/peers` lists connected peers. Any line that does not begin with a recognized
command is sent as a chat message. `/quit` closes STUIP-ID cleanly.

### Create and manage servers

```text
/create peer1 server01 minecraft
/list peer1
/status peer1 server01
/start peer1 server01
/restart peer1 server01
/stop peer1 server01
/delete peer1 server01
```

`/delete` permanently deletes the selected server. Server IDs may contain only
letters, numbers, `_`, and `-`.

Available template aliases:

| Alias | Minecraft distribution |
| --- | --- |
| `minecraft`, `vanilla`, `minecraft121` | Vanilla 1.21.1 |
| `minecraft120` | Vanilla 1.20.1 |
| `forge`, `forge121` | Forge 1.21.1 |
| `forge120` | Forge 1.20.1 |

The receiving peer downloads an allowlisted template when it is first needed.

### Players and Minecraft console

```text
/command peer1 server01 list
/command peer1 server01 say Hello from STUIP-ID
/command peer1 server01 whitelist list
/command peer1 server01 op PlayerName
```

Use the Minecraft `list` command to see the online players. Remote console
access is restricted to this allowlist: `ban`, `ban-ip`, `banlist`, `deop`,
`difficulty`, `gamemode`, `gamerule`, `kick`, `list`, `op`, `pardon`,
`pardon-ip`, `save-all`, `save-off`, `save-on`, `say`, `seed`, `time`,
`weather`, and `whitelist`. Arbitrary shell commands are never executed.

### Server configuration

```text
/config peer1 server01 motd My-server
/config peer1 server01 max-players 10
/config peer1 server01 difficulty normal
```

The current command syntax accepts a single value without spaces. Restart the
server after changing a property when Minecraft requires it.

### P2P Minecraft tunnels

```text
/tunnel peer1 server01
/tunnel peer1 server01 25566
/tunnels
/untunnel 25565
```

The default local port is `25565`. After opening the tunnel, connect the local
Minecraft client to `localhost:25565` (or the custom port). The tunnel listens
only on the local machine, and the P2P control channel does not require an HTTP
server, domain, or router port-forward.

### Quick two-peer test

On the host peer:

```sh
STUIP_ACCEPT_MINECRAFT_EULA=TRUE STUIP-ID <private-room>
```

On the other peer:

```sh
STUIP-ID <private-room>
```

Then run:

```text
/peers
/create peer1 server01 minecraft
/start peer1 server01
/status peer1 server01
/command peer1 server01 list
/tunnel peer1 server01 25565
```

Open Minecraft on the peer that created the tunnel and connect to
`localhost:25565`.

Before the first production release:

1. Run `npm test`.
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

## Keep the release available

To keep the release downloadable, install the included user service:

```sh
mkdir -p ~/.config/systemd/user
cp deploy/stuip-id-seeder.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now stuip-id-seeder.service
```

Keep at least one trusted seeder online so new peers can install the release.
