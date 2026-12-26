---
title: "Start with your existing agent"
summary: Install the binary, connect an agent and read your first memory
---

# Start with your existing agent

Install the native binary on macOS or Linux:

```sh
curl -fsS https://neosian.com/install | sh
"$HOME/.neosian/bin/neosian" setup --write
"$HOME/.neosian/bin/neosian" setup --check
```

Setup works locally without an account. If your host offers device sign-in,
run `neosian login --host URL` with its
HTTPS discovery URL after installation and before setup. See `neosian docs login`
for device approval, recording controls and headless connections.

Use the installer's printed absolute path if you selected another directory.
It preserves existing commands, so a plain `neosian` may still run an older
installation. Use `neosian status` to inspect running, PATH and registered paths;
update using the installer or package manager that owns that installation.

To check where the installer was built before it runs, take it from the
GitHub Release and verify it with the GitHub CLI. Every file of a release has
such an attestation from 3.4.3 on:

```sh
gh release download -R mausa-ai/neosian -p neosian-installer.sh
gh attestation verify neosian-installer.sh -R mausa-ai/neosian
sh neosian-installer.sh
```

Windows installers and MSI are on the GitHub Release. Package manager
alternatives are `npm install -g neosian` and `cargo install neosian --locked`.
Cargo builds from source with the pinned Rust toolchain. There is no Python
runtime or model-provider account requirement. See `neosian docs migration`
when upgrading from v1.

Setup connects Claude Code, Codex, OpenCode, Muse Code, Pi and interactive
Cursor through MCP and hooks, and Antigravity CLI and Mistral Vibe through
MCP and hooks that read each turn back from the client's own files. It registers the executable running it;
`--binary PATH` selects an explicit binary. Inspect its preview before
`--write`; `--write --yes` connects all detected clients in scripts.
`--at CLIENT=DIR` overrides a client directory for that invocation.

`setup --check` inspects saved registrations without rewriting them and tests
the running binary through MCP initialization, tool discovery and a temporary
memory write/read. It removes that temporary store afterward. Add `--client C`
to check one client, repeat the same `--at` override if used, and add `--json`
for a structured report. `--check` cannot be combined with `--write`.
Storage, profile sources, required environment variable names and capture policy
are reported without opening the configured stores or printing credential values.
Exit 0 means these checks passed; exit 1 means a finding or probe needs attention.
PATH differences are advisory. Source connectivity and permissions, the client's
own environment, connection and hook delivery still need checking in that client.

Restart your agent after updating registrations, review its hook trust settings,
and confirm that `neosian` connects (`neosian-memory` on a registration an earlier
release made that `neosian setup --refresh` has not moved). Its memory index points to
small documents under mounted scopes. The `memory` tool reads and edits them;
hooks record conversations and supply startup context. The `docs` tool reads
these same versioned pages. `list_skills` and `load_skill` expose reusable
instructions, including `handoff` and `upkeep`.

`neosian update` installs a newer release and refreshes the registrations that
already exist; restart your agent afterward. It does not install a new major:
to move from 2.20.0 to 3.0.0, install 3.0.0 with the command it prints or
through the installer or package manager that owns the installation, then run
`neosian setup --refresh` (see "Installation and updates" in `neosian docs
cli`). Codex setup also installs a native
`$neosian-upkeep` entry. Run `neosian setup --client codex --write` once if your
installation predates it, then `neosian setup --client codex --check`. In Codex, type
`$neosian-upkeep Review /project and show proposed changes before applying anything.`
Restart Codex if its skill picker has not refreshed. The current conversation
does the review; neosian does not start or schedule another model session.

Try the same operations directly:

```sh
neosian memory create /memories/decision --scope user:demo --content 'Keep the decision and its reason.'
neosian memory view /memories/decision --scope user:demo
neosian memory versions /memories/decision --scope user:demo --json
```

The default home is `~/.neosian`; `NEOSIAN_HOME` or `--root DIR` selects
another. `--scope` mounts one scope at `/memories`. Without explicit mounts,
the local username and project directory derive `/user` and `/project`.
Those defaults are local conveniences, not portable cross-machine identity.
Use a portable profile to keep explicit source identity across machines:

```sh
neosian profile init work --write
neosian profile bind work --source workspace --root /absolute/path/to/knowledge --project "$PWD" --write
neosian setup --profile work --client codex
```

Profiles default to capture off; memory and selected skills still work.
Import/export carries the selection without local bindings or credentials.
Read `neosian docs profiles` to connect shared sources, opt into recording,
and enforce server permissions independently of the agent account. Existing
profile-free setups continue to record as described above.

FileStore needs no service. For Postgres or a remote state process, read
`neosian docs topology`. To implement an HTTP client or custom backend,
read `neosian docs wire` and `neosian docs stores`.
