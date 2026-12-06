//! G-10 items 1-2 and R-017 items 1-3 (closing.md "Phase 5 stable
//! release"): the install routes a real resident daemon serves through the
//! built `arcctl plugins list`, and the offline local fallback round trip
//! for all 11 vendors, including the four hook-only vendors.
use crate::{
    coordination,
    policy_daemon::{Mode, PolicyDaemon},
    support::{tree, VENDORS},
};
use serde_json::json;
use std::{fs, path::Path};

/// The vendors whose official documentation offers a usable marketplace or
/// catalogue for ARC's adapter package, which is therefore primary.
const MARKETPLACE_PRIMARY: [&str; 3] = ["claude-code", "antigravity", "pi"];

/// G-10 items 1-2, R-017 items 1 and 3: for all 11 vendors,
/// `arcctl plugins list --json` serves `install_routes` with exactly one
/// local fallback equal to `arcctl plugins install <vendor>`, exactly one
/// primary route listed first, a cited https official route only where one
/// exists (never for Command Code), the local route primary for every
/// vendor without a usable marketplace, and `not_submitted` everywhere. The
/// text listing shows the same routes.
#[test]
fn plugins_list_serves_install_routes_for_all_eleven_vendors() {
    let _serial = coordination::serial();
    let rig = PolicyDaemon::prepare(Mode::Production).start();
    let report = rig.json(&["plugins", "list"]);
    let vendors = report["vendors"].as_array().unwrap();
    let ids: Vec<&str> = vendors
        .iter()
        .map(|v| v["descriptor"]["vendor_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, VENDORS);
    let mut primary_official = Vec::new();
    for record in vendors {
        let id = record["descriptor"]["vendor_id"].as_str().unwrap();
        let routes = record["descriptor"]["install_routes"]
            .as_array()
            .unwrap_or_else(|| panic!("{id}: no install_routes in {record}"));
        assert!(routes[0]["primary"].as_bool().unwrap(), "{id}: {routes:?}");
        assert_eq!(routes.iter().filter(|r| r["primary"] == true).count(), 1);
        let local: Vec<_> = routes.iter().filter(|r| r["kind"] == "local").collect();
        assert_eq!(local.len(), 1, "{id}");
        assert_eq!(
            local[0]["command_or_url"],
            format!("arcctl plugins install {id}")
        );
        assert!(local[0]["citation_url"].is_null(), "{id}");
        for route in routes {
            assert_eq!(route["listing_status"], "not_submitted", "{id}: {route}");
            if route["kind"] != "local" {
                assert!(["marketplace", "catalogue"].contains(&route["kind"].as_str().unwrap()));
                for field in ["command_or_url", "citation_url"] {
                    let url = route[field].as_str().unwrap();
                    assert!(url.starts_with("https://"), "{id}: {route}");
                }
            }
        }
        if routes[0]["kind"] != "local" {
            primary_official.push(id);
        }
        if id == "command-code" || id == "grok-build" || id == "opencode" {
            assert_eq!(routes.len(), 1, "{id}: no cited official route");
        }
    }
    assert_eq!(primary_official, MARKETPLACE_PRIMARY);
    let text = rig.arcctl(&["plugins", "list"]);
    assert!(text.status.success(), "{text:?}");
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains(
        "Install route (primary): Marketplace · https://claude.com/marketplace/plugins · docs https://code.claude.com/docs/en/discover-plugins · ARC listing not submitted"
    ), "{text}");
    for id in VENDORS {
        assert!(
            text.contains(&format!(
                "Local fallback · arcctl plugins install {id} · ARC listing not submitted"
            )),
            "{id}"
        );
    }
    assert_eq!(
        text.matches("Install route (primary): ").count(),
        VENDORS.len()
    );
}

/// R-017 items 1-2 (G-10 items 1 and 5) for all 11 catalogue vendors: the
/// exact local route `command_or_url` a real resident daemon serves in
/// `arcctl plugins list --json`, run as given (no added `--scope`, so the
/// default user scope), installs offline into fixture vendor configuration
/// that already holds another product's hooks and unrelated user settings,
/// and `arcctl plugins uninstall <vendor>` restores every file in HOME byte
/// for byte. The daemon is stopped before the first install, so no daemon,
/// PATH tool or network is involved in the round trip. The four hook-only
/// vendors (cursor, grok-build, kiro, command-code) take their `arcctl
/// hooks install|uninstall` route, whose notice precedes the first write.
/// The shared settings files are in the hook installers' canonical
/// encoding, as in their own byte-identity tests.
#[test]
fn local_fallback_installs_and_uninstalls_offline_with_a_byte_exact_undo() {
    let _serial = coordination::serial();
    let mut rig = PolicyDaemon::prepare(Mode::Production).start();
    let report = rig.json(&["plugins", "list"]);
    rig.stop();
    let routes: Vec<(String, String)> = report["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| {
            let id = record["descriptor"]["vendor_id"]
                .as_str()
                .unwrap()
                .to_owned();
            let local = record["descriptor"]["install_routes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|route| route["kind"] == "local")
                .unwrap_or_else(|| panic!("{id}: no local route"));
            (id, local["command_or_url"].as_str().unwrap().to_owned())
        })
        .collect();
    let ids: Vec<&str> = routes.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, VENDORS);
    let home = &rig.home;
    for (path, text) in [
        (".claude/settings.json", "{\n  \"theme\": \"dark\",\n  \"hooks\": {\"PreToolUse\": [{\"matcher\": \"Bash\", \"hooks\": [{\"type\": \"command\", \"command\": \"other-vendor-guard\"}]}]}\n}\n"),
        (".codex/config.toml", "model = \"fixture\"\n[features]\nhooks = true\n"),
        (".qwen/settings.json", "{\"hooks\":{\"PreToolUse\":[{\"matcher\":\"*\",\"hooks\":[{\"type\":\"command\",\"command\":\"other-tool\"}]}]},\"ui\":{\"theme\":\"x\"}}\n"),
        (".gemini/config/hooks.json", "{\"hooks\":[{\"event\":\"PreToolUse\",\"command\":\"other\"}]}\n"),
        (".pi/agent/settings.json", "{\"defaultModel\":\"x\",\"packages\":[\"npm:other-pkg\"]}\n"),
        (".config/opencode/opencode.json", "{\"$schema\":\"https://opencode.ai/config.json\",\"plugin\":[\"other-plugin\"]}\n"),
        (".dsh/cordis.patch.yml", "plugins:\n  other: {}\n"),
        (".grok/hooks/guard.json", "{\"hooks\":{\"PreToolUse\":[{\"matcher\":\"Bash\",\"hooks\":[{\"type\":\"command\",\"command\":\"bin/user-guard.sh\",\"timeout\":10}]}]}}\n"),
        (".kiro/hooks/lint.json", "{\"version\":\"v1\",\"hooks\":[{\"name\":\"lint\",\"trigger\":\"PostFileSave\",\"action\":{\"type\":\"command\",\"command\":\"npm run lint\"}}]}"),
    ] {
        write(&home.join(path), text.as_bytes());
    }
    // Another product's hook in the same event list ARC appends to, and the
    // user's unrelated settings, in the installers' canonical encoding.
    write(
        &home.join(".cursor/hooks.json"),
        &canonical(json!({"version": 1, "hooks": {"preToolUse": [
            {"command": "other-cursor-hook", "matcher": "Shell"},
        ]}})),
    );
    write(
        &home.join(".commandcode/settings.json"),
        &canonical(json!({"model": "claude-sonnet", "hooks": {"PreToolUse": [
            {"matcher": "write|edit", "hooks": [
                {"type": "command", "command": "./.commandcode/hooks/guard-tools.sh", "timeout": 10},
            ]},
        ]}})),
    );
    let before = tree(home);
    for (vendor, route) in &routes {
        assert_eq!(route, &format!("arcctl plugins install {vendor}"));
        let argv: Vec<&str> = route.split(' ').collect();
        assert_eq!(argv[0], "arcctl", "{route}");
        let install = rig.arcctl(&argv[1..]);
        assert!(install.status.success(), "{vendor}: {install:?}");
        let notice = String::from_utf8_lossy(&install.stderr);
        assert!(
            notice.contains("Nothing has been written yet."),
            "{vendor}: {notice}"
        );
        assert!(notice.contains("user scope"), "{vendor}: {notice}");
        assert!(
            notice.contains(&format!(
                "Undo: arcctl plugins uninstall {vendor} --scope user"
            )),
            "{vendor}: {notice}"
        );
        assert_ne!(tree(home), before, "{vendor}: install wrote nothing");
        let uninstall = rig.arcctl(&["plugins", "uninstall", vendor]);
        assert!(uninstall.status.success(), "{vendor}: {uninstall:?}");
        assert_eq!(tree(home), before, "{vendor}: HOME is not byte-identical");
    }
    // A second uninstall of a hook-only vendor finds nothing and succeeds.
    let again = rig.arcctl(&["plugins", "uninstall", "cursor"]);
    assert!(again.status.success(), "{again:?}");
    assert!(String::from_utf8_lossy(&again.stderr).starts_with("No ARC package for Cursor"));
    assert_eq!(tree(home), before);
}

/// Hook-only vendors refuse `--package` before any write, a dry run writes
/// nothing, and `plugins update` keeps refusing them; an explicit
/// `--scope workspace` still installs into, and uninstalls from, the
/// workspace only.
#[test]
fn hook_only_local_route_refuses_a_package_and_honours_dry_run_and_workspace_scope() {
    let rig = PolicyDaemon::prepare(Mode::Production);
    let home = &rig.home;
    let project = rig.fixture.root.join("project");
    write(&project.join(".kiro/hooks/lint.json"), b"{}\n");
    let before = tree(&rig.fixture.root);
    let reviewed = rig.fixture.root.join("reviewed-package");
    let reviewed = reviewed.to_str().unwrap();
    let keys = rig.fixture.root.join("keys.json");
    let keys = keys.to_str().unwrap();
    let package = rig.arcctl(&["plugins", "install", "cursor", "--package", reviewed]);
    assert!(!package.status.success());
    let stderr = String::from_utf8_lossy(&package.stderr);
    assert!(
        stderr.starts_with("PLUGINS_INSTALL_PACKAGE_UNSUPPORTED\n"),
        "{stderr}"
    );
    assert!(stderr.contains("Nothing was written."), "{stderr}");
    let dry = rig.arcctl(&["plugins", "install", "grok-build", "--dry-run"]);
    assert!(dry.status.success(), "{dry:?}");
    assert!(String::from_utf8_lossy(&dry.stderr).contains("Dry run: nothing was written."));
    let update = rig.arcctl(&[
        "plugins",
        "update",
        "kiro",
        "--package",
        reviewed,
        "--trusted-keys",
        keys,
        "--scope",
        "user",
    ]);
    assert!(!update.status.success());
    assert!(
        String::from_utf8_lossy(&update.stderr).starts_with("PLUGINS_PACKAGE_UNSUPPORTED_VENDOR\n")
    );
    assert_eq!(
        tree(&rig.fixture.root),
        before,
        "refusals and the dry run wrote nothing"
    );

    let workspace = project.to_str().unwrap();
    let scoped = ["--scope", "workspace", "--workspace", workspace];
    let install = rig.arcctl(&[&["plugins", "install", "kiro"][..], &scoped].concat());
    assert!(install.status.success(), "{install:?}");
    assert!(project.join(".kiro/hooks/arc-guard.json").is_file());
    assert!(!home.join(".kiro").exists(), "the user scope is untouched");
    let uninstall = rig.arcctl(&[&["plugins", "uninstall", "kiro"][..], &scoped].concat());
    assert!(uninstall.status.success(), "{uninstall:?}");
    assert_eq!(tree(&rig.fixture.root), before);
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Two-space pretty JSON with sorted keys and a trailing newline.
fn canonical(value: serde_json::Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(&value).unwrap();
    bytes.push(b'\n');
    bytes
}
