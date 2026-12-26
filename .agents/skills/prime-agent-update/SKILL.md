---
name: prime-agent-update
description: Rebuild, repackage, verify, and install the local Prime Agent source build (the analogue of `pi update`). Use when the user asks to update/upgrade/reinstall/redeploy prime-agent, roll it back to a previous version, list installed versions, or when `prime-agent` misbehaves after a repo change. Also covers the llm-proxy model wiring.
---

# prime-agent-update

`prime-agent update` (the built-in command) only upgrades to a **published** Rust
release. A local **source** build never publishes, so updates go through
`~/bin/prime-agent-update`.

## Commands

```bash
prime-agent-update                 # make package -> verify -> install -> repoint current
prime-agent-update --no-build      # reinstall from the newest existing tarball (fast)
prime-agent-update --pull          # git pull --ff-only first (refuses on a dirty tree)
prime-agent-update --list          # installed versions + which is current
prime-agent-update --rollback [v]  # repoint `current` (interactive pick without an arg)
prime-agent-update --verify-only   # check the installed artifact
prime-agent-update --write-models  # write ~/.prime/agent/models.json if absent
PRIME_AGENT_VERIFY_SKILLS=1 prime-agent-update --verify-only   # deep: skill-source proof
```

Useful env: `PRIME_AGENT_REPO`, `PRIME_AGENT_BASE`, `PRIME_AGENT_KEEP` (default 3).

## Install layout (do not "simplify" this into a symlink)

```
~/.local/bin/prime-agent                launcher script (exec's by absolute path)
~/.local/share/prime-agent/current   -> <version>-<platform>/
~/.local/share/prime-agent/<version>-<platform>/   exe + package.json + skills/ +
                                        prime-agent-runtime/ + models.bundled.json
~/.prime/agent/                          config dir: settings.json, models.json, sessions/
```

## Three non-obvious facts (verified, do not re-derive)

1. **A bare symlink breaks it.** The binary resolves its exe-adjacent package
   layout from `argv[0]`/exe dir and **does not resolve symlinks**. Through a
   symlink in `~/.local/bin` the exe dir looks like `~/.local/bin`, the assets are
   not found, and the binary silently falls back to the **compile-time dev
   workspace** (`CARGO_MANIFEST_DIR` is baked into the binary). That means a
   symlinked install quietly serves skills from the source repo. The launcher
   pins `PI_PACKAGE_DIR` and exec's an absolute path instead.
   Proof: `prime-agent prompt | grep '<location>'` must show
   `.local/share/prime-agent/`, never `<repo>/skills`.

2. **Headless/print mode reads the settings default model (fixed in 0.10.10).**
   Up to 0.9.8, `select_model()` (`crates/pa-cli/src/print_runtime.rs`) only
   consulted a hardcoded built-in default table, never
   `settings.defaultProvider/defaultModel`; a miss fell back to the first
   catalog entry (an `amazon-bedrock` fixture) and failed with
   `No AWS credentials available for Bedrock`. The launcher used to inject
   `--provider/--model` for run mode to work around that. Since 0.10.10 the
   headless path reads the settings defaults (and an explicit
   `--provider/--model` would override a resumed session's own model), so the
   launcher no longer injects anything — it only pins `PI_PACKAGE_DIR` and
   execs. After a rollback to 0.9.x, pass `--provider/--model` explicitly for
   `-p` runs. `PI_PROVIDER`/`PI_MODEL` env vars are **not** honored by
   prime-agent.


3. **`PI_*` env collision with this harness.** pi exports `PI_MODEL`,
   `PI_PROVIDER`, `PI_CODING_AGENT`, `PI_SESSION_*`, `PI_REASONING_LEVEL` into
   child processes, and prime-agent reads `PI_*` too. Starting prime-agent from
   inside a pi session inherits them. `PI_PACKAGE_DIR` and `PI_OFFLINE` are the
   product's own wire identifiers.

## Model wiring (llm-proxy)

`~/.prime/agent/models.json` declares provider `llmproxy-anthropic`
(`api: "anthropic-messages"`, `baseUrl: http://127.0.0.1:24080`) with the four
tier models `opus` / `sonnet` / `haiku` / `fable` — the same schema pi uses in
`~/.pi/agent/models.json`. `apiKey` holds the **name** of an env var
(`resolve_config_value` prefers the env var, else the literal), so no secret is
ever written to disk; llm-proxy accepts any key locally.

`settings.json` additionally sets `defaultProvider`/`defaultModel`/
`defaultThinkingLevel`/`theme` (mirroring pi) — these drive **interactive** mode
(see fact 2 for headless).

```bash
prime-agent model list                 # confirm the four rows are listed
prime-agent -p "Reply with exactly: PONG"    # end-to-end through llm-proxy
```

Measured limits (llm-proxy): all tiers 1M context; `max_tokens` 64000 works for
opus/sonnet/fable but **haiku hangs above ~32000** — its entry is capped at 32000.

## Build/verify gates

`make package` runs `scripts/package_release.py`, which builds
`cargo build --release -p pa-cli`, stages the exe-adjacent layout, pins the
version and tars it into `target/release-package/` (`binaries.json` +
`SHA256SUMS`). On macOS there is no debug-split; that is Linux-only.
`make release-dry-run` is the CI-parity lane (`manifest.json`, end-to-end
verification, publishable artifacts).
