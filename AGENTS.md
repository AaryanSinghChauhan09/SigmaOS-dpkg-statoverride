# AGENTS.md — SigmaOS-dpkg-statoverride

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; feature branches only for work needing tests.
- Tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- `dpkg-statoverride`-compatible diversion manager: `/var/lib/dpkg/diversions`
  3-line entries (original, divert-to, package/`:`), add/remove/list/
  listpackage/truename, --package/--local/--divert/--rename/--test/
  --quiet, --admindir/--instdir/--root (parse-order admin-dir reset),
  atomic `diversions-new`+rename writes, glob --list patterns.
- Differential-verified against real dpkg-statoverride 1.22.x: messages,
  clash/mismatch errors, exit codes, DB bytes, and rename file ops.

## Repository Skill

- Read `.agents/skills/sigmaos-dpkg-statoverride-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
