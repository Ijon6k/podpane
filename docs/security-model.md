# Security Model

Podpane manages local and production container engines without installing background agents or collecting telemetry.

## 1. Agentless Multiplexed SSH

Remote hosts connect over a single `russh` connection that multiplexes:

- **Engine API:** `direct-streamlocal@openssh.com` Unix socket forwarding (falling back to `docker`/`podman system dial-stdio` when streamlocal forwarding is disabled)
- **Exec / PTY:** Container exec over Engine API or validated, POSIX-quoted host commands (`systemctl`, `journalctl`)
- **File Explorer:** Restricted SFTP access scoped to lightweight stack text files inside the active project directory
- **Local Port Forwarding:** `direct-tcpip` bound strictly to `127.0.0.1` so forwarded ports are never exposed to the LAN

## 2. Host Key & Credential Handling

- **Known Hosts Verification:** Server public keys are verified using SHA-256 fingerprints against `known_hosts` (including hashed `|1|` entries). Unknown hosts require explicit confirmation; changed keys are blocked.
- **SSH Agent Priority:** Uses the OS SSH agent (`SSH_AUTH_SOCK` on Unix, `\\.\pipe\openssh-ssh-agent` on Windows) before reading key files.
- **No Plaintext Secrets:** Passphrases, SSH passwords, and registry credentials are stored only in the native OS keyring (Windows Credential Manager, macOS Keychain, Linux Secret Service) and zeroized from memory after use.
- **Bastion Isolation:** `ProxyJump` uses end-to-end `direct-tcpip` tunneling with `ForwardAgent` disabled by default.

## 3. Engine-Enforced Safe Mode

Remote SSH hosts default to `ReadOnly` on connect. Mutating operations (`stop`, `kill`, `remove`, `prune`, `systemd` control, file save, deploy) are rejected inside `podpane-engine` before any request leaves the client unless explicitly unlocked for the session.

## 4. Local-Only Diagnostics & Redaction

Daily rolling logs and crash files are written strictly to the local OS data directory and are never uploaded automatically. Crash reports pass through a deterministic sanitizer that strips IP addresses, private keys, tokens, secret environment values, and local usernames.
