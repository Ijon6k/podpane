# Security Policy

## Reporting a Vulnerability

Do not open a public GitHub issue for security vulnerabilities, credential leaks, or remote code execution bugs.

Report security issues privately via GitHub Security Advisories (`Security` -> `Advisories` -> `Report a vulnerability`) on the repository. Include:

- Affected Podpane version and OS / container engine
- Steps to reproduce or minimal proof of concept
- Impact assessment (for example, SSH host key bypass, command injection, or secret exposure)

We aim to acknowledge reports within 48 hours and provide a remediation timeline once verified.

## Security Guarantees

- **100% Local-Only:** Podpane collects zero telemetry and never uploads logs or crash reports automatically.
- **OS Keyring Storage:** SSH passphrases, passwords, and registry credentials are stored only in native OS secret stores (Windows Credential Manager, macOS Keychain, Linux Secret Service).
- **Safe Mode Write-Lock:** Mutating operations on remote SSH hosts are blocked inside `podpane-engine` unless explicitly unlocked for the active session.
- **Strict SSH Verification:** Host keys are checked against `known_hosts` with SHA-256 fingerprints; mismatched keys are rejected.

See [docs/security-model.md](docs/security-model.md) for architectural details.
