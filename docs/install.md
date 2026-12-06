# Installing and removing ARC

This guide covers ARC itself, the `arcctl` CLI, the `arc-daemon` resident
service and the desktop app, on macOS. Work through it in order: preview,
install, check the login service and status, verify the release, add vendor
adapters, and uninstall when you are done. Every command runs in your user
account. ARC never uses `sudo` or a system-wide launchd domain.

Windows and Linux install, Developer ID signing and notarization, and
marketplace listings are not covered here yet.

## 1. Preview the install

```sh
arcctl setup install --dry-run
```

The preview prints the same approval notice as a real install, and the plan
of every file and registration ARC would create. It writes nothing. The
notice states the approvals ARC asks for (SRS DEC-023):

- **Background residency**: a login service that starts `arc-daemon` when you
  log in.
- **Measurement**: what ARC measures, which is processes started through ARC,
  their CPU, memory and I/O, and host pressure.
- **Plugin hooks**: one hook per vendor you select, installed through that
  vendor's documented configuration.
- **Process termination**: ARC stops only jobs it owns, and only after
  re-checking their identity.
- **Deletion**: automatic cleanup removes only paths ARC owns.

## 2. Install

```sh
arcctl setup install
```

The installer shows the notice and asks `[y/N]`. The default is No, and
nothing is written before you answer yes. In a script, pass `--yes` to
confirm. Without a terminal and without `--yes`, the installer exits at once
and writes nothing.

The install does the following:

1. Copies `arcctl` and `arc-daemon` into a user-scope prefix under your home
   directory.
2. Initializes the ARC database and protocol version.
3. Writes a user LaunchAgent plist in `~/Library/LaunchAgents` and registers
   it with `launchctl bootstrap gui/<uid> <plist>` (see section 3).
4. Installs adapters only for the vendors you select, through the
   transactional `arcctl plugins install` route (see section 7).

To verify the release before anything is written, pass its manifest, as in
`arcctl setup install --manifest <file> --trusted-key <keys.json>`. Section 6
describes the manifest. A release that fails verification is refused before
the first write.

## 3. The login service

The LaunchAgent starts `arc-daemon` in your login session, so measurement and
admission control keep running when no terminal or desktop window is open. It
lives in your user `gui/<uid>` domain. ARC never installs a LaunchDaemon or a
system-domain service.

To install without a login service, pass the flag below. This is also what
happens when `launchctl` refuses the registration.

```sh
arcctl setup install --no-login-service
```

## 4. Least-privilege mode

Without the login service, ARC still installs, in reduced mode.
`arcctl setup status --json` then reports `"mode": "least_privilege"`. It
also names what is reduced, the cause and the recovery command:

```json
{
  "schema_version": 1,
  "mode": "least_privilege",
  "reduced": ["login_service"],
  "reason": "flag",
  "recovery_command": "arcctl setup install --yes"
}
```

`reason` is `flag` when you passed `--no-login-service`, and
`launchctl_refused` when `launchctl` refused the registration. In this mode
`arc-daemon` runs only while you start it yourself or the desktop app is
open. `arcctl status` and the desktop show the same warning. To restore the
login service, run the recovery command, `arcctl setup install --yes`,
without `--no-login-service`.

## 5. Status

```sh
arcctl setup status --json
arcctl status --json
```

`arcctl setup status --json` reads ARC's setup state without a daemon. It
reports `not_installed`, `full` or `least_privilege`.

`arcctl status --json` adds the daemon's state:
- `daemon`: `running` or `unavailable`;
- `protocol_version`;
- `least_privilege`: the setup state above;
- `resource_control`: the platform's resource-control capabilities.

On macOS, a hard RAM limit and a hard process-group limit are `unsupported`,
process-group control is `partial`, and admission/priority control is
`supported`. ARC never shows an unsupported limit as 0%. `arcctl daemon
status --json` prints the same report.

## 6. Verify a release

A release directory has this layout:

| Path | Contents |
|---|---|
| `bin/` | `arcctl`, `arc-daemon` |
| `desktop/` | the desktop bundle files |
| `adapters/<vendor>/` | each adapter package `arcctl plugins package <vendor>` generates: `claude-code`, `codex`, `antigravity`, `qwen-code`, `deepseek-harness`, `pi`, `opencode` |
| `LICENSE`, `CHANGELOG.md`, `SBOM.json`, `INSTALL.md`, `COMPATIBILITY.md` | the release documents (`INSTALL.md` is this guide) |

The publisher writes the manifest from the repository root:

```sh
arcctl release manifest <release-dir> --out release.manifest.json --source .
```

This command does three things:
1. It writes `SBOM.json` into the release, from `Cargo.lock` and `bun.lock`.
2. It records every file with its SHA-256, size, version and protocol major.
3. It pins the SHA-256 of both lockfiles.
4. It records each adapter package's permission disclosure: the hook the
   vendor runs on each tool call, what it can see, what it can change or
   block, and where a user-scope install writes (`~/`-relative). The text
   comes from the same source the `arcctl plugins install` notice prints.

It refuses a release with a missing document or adapter package. It also
refuses one where `Cargo.toml` `[workspace.package] version`, the
`package.json` versions (`apps/desktop`, `packages/plugin-sdk`) and the
`arcctl` version differ. The manifest is signed as `release.manifest.json.sig`,
a detached Ed25519 signature over the manifest's exact bytes, in the same
format as `arcctl plugins update` uses.

Before installing, check the release:

```sh
arcctl release verify <release-dir> --manifest release.manifest.json --trusted-key keys.json
```

`keys.json` pins the publisher's public keys:

```json
{"format_version": 1, "keys": [{"key_id": "...", "algorithm": "ed25519", "public_key": "<64 hex>"}]}
```

The command exits non-zero and names the offending path for any of these:
- a changed byte (`changed`);
- a missing or extra file (`missing`, `extra`);
- a version or protocol-major mismatch (`version`, `protocol_major`);
- a bad, missing or unpinned signature (`signature`);
- a missing license, changelog, SBOM, guide, compatibility matrix or adapter
  package (`completeness`);
- a lockfile pin that differs from the SBOM (`lockfile`);
- an adapter entry with no permission disclosure (`completeness`) or with one
  that differs from the notice this `arcctl` prints (`changed`), named as
  `adapters/<vendor>`.

The message looks like `RELEASE_VERIFY_REFUSED (changed): bin/arcctl`.
Without `--trusted-key`, the signature is not checked; the output says it is
an unsigned check.

## 7. Vendor adapter routes

Every vendor has ARC's maintained local fallback, `arcctl plugins install
<vendor>`. It installs into your user scope by default; add `--scope workspace
--workspace <dir>` to install into one project instead. Undo it with
`arcctl plugins uninstall <vendor>` (with the same `--scope` flags for a
workspace install). The install prints the permission notice before any write,
`--dry-run` prints it and writes nothing, and the uninstall removes only ARC's
own files and entries.

The table also lists a marketplace or catalogue route where the vendor's
official documentation offers one. The primary route is the one to try first.
ARC has not submitted a listing to any marketplace or catalogue, so searching
a marketplace does not find ARC yet. `arcctl plugins list` and the desktop
Plugins view show the same routes.

| Vendor | Primary route | Local fallback | Official route (documentation) | ARC listing |
|---|---|---|---|---|
| Claude Code | Marketplace | `arcctl plugins install claude-code` | [Claude Marketplace](https://claude.com/marketplace/plugins) ([docs](https://code.claude.com/docs/en/discover-plugins)) | not submitted |
| Codex | Local fallback | `arcctl plugins install codex` | [plugin browser](https://learn.chatgpt.com/docs/plugins) (`/plugins` in Codex) | not submitted |
| Cursor | Local fallback | `arcctl plugins install cursor` | [Cursor Marketplace](https://cursor.com/marketplace) ([docs](https://cursor.com/docs/plugins)) | not submitted |
| Antigravity | Marketplace | `arcctl plugins install antigravity` | [Antigravity Marketplace](https://antigravity.google/docs/marketplace) | not submitted |
| Grok Build | Local fallback | `arcctl plugins install grok-build` | none: its documentation names only user-configured marketplace sources | — |
| Kiro | Local fallback | `arcctl plugins install kiro` | [Kiro registry](https://kiro.dev/registry/) ([powers docs](https://kiro.dev/docs/powers/)) | not submitted |
| Qwen Code | Local fallback | `arcctl plugins install qwen-code` | [extension gallery](https://geminicli.com/extensions/) ([docs](https://qwenlm.github.io/qwen-code-docs/en/users/extension/introduction/)) | not submitted |
| DeepSeek Harness | Local fallback | `arcctl plugins install deepseek-harness` | [`dsh-plugin` topic](https://github.com/topics/dsh-plugin) ([README](https://github.com/deepseek-ai/deepseek-harness)) | not submitted |
| Pi | Catalogue | `arcctl plugins install pi` | [Pi package gallery](https://pi.dev/packages) ([docs](https://docs.pi.dev/latest/packages)) | not submitted |
| Command Code | Local fallback | `arcctl plugins install command-code` | none: its documentation shows no marketplace | — |
| OpenCode | Local fallback | `arcctl plugins install opencode` | none: its documentation installs plugins from npm, git or a directory | — |

The official routes were read from the vendors' documentation on 2026-12-06.

ARC packages seven vendors as native packages. Cursor, Grok Build, Kiro and
Command Code use a hook entry instead of a package. For these four,
`arcctl plugins install <vendor>` installs ARC's hook entry through the same
transactional route as `arcctl hooks install <vendor>`: the same permission
notice and trust review before any write, the same rollback if a write fails,
and the same `--dry-run`. `arcctl plugins uninstall <vendor>` removes ARC's
hook entry and nothing else, then deletes ARC's empty lock file beside the
vendor's settings, so the files are as they were before the install. Other
products' hooks and your own settings in the same file stay where they are.
These four vendors have no package, so `--package <dir>` is refused for them,
and `arcctl plugins package` and `arcctl plugins update` do not apply to them.

```sh
arcctl plugins install cursor --dry-run
arcctl plugins install cursor
arcctl plugins uninstall cursor
```

The hook installers write the vendor's settings file in their canonical JSON
form (two-space indentation, sorted keys). A settings file in another layout is
rewritten in that form on the first install. Its entries are kept, but an
empty event list that ARC added (for example Cursor's `preToolUse`) can remain
after the uninstall.

## 8. Uninstall completely

```sh
arcctl setup uninstall --dry-run
arcctl setup uninstall
```

The uninstall shows the same notice and confirmation as install (`--yes` in
scripts). It removes only what ARC owns:

- ARC's LaunchAgent: booted out of `gui/<uid>` and its plist deleted;
- the ARC IPC socket and its anchor;
- ARC's hook entries and adapter packages for every installed vendor, through
  the transactional `arcctl plugins uninstall`. Other products' hooks and
  your own settings in the same files are left byte-for-byte unchanged;
- ARC's files: binaries, database and setup state.

It never touches the following:

- a running job, even one ARC manages: an `arcctl exec` job keeps running and
  exits normally;
- your projects, browser profiles, chats and transcripts;
- another product's plugin settings.

By default no ARC history remains. To keep a redacted uninstall diagnostic of
ARC's own history, pass `--keep-history`:

```sh
arcctl setup uninstall --keep-history
```

The diagnostic carries no home-directory path, command-line secret or
conversation text. The summary lists what was removed, what was kept and how
many jobs were left running. If any step fails, the uninstall names it and
exits non-zero. Running it again finishes the job; once nothing of ARC is
left, it is a no-op success.
