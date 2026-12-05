//! Lane C route agreement: with endpoint facts, an npm, pnpm or Yarn build
//! or test shorthand that does not resolve to one local class keeps the
//! answer the syntax and endpoint route gives the same argv. That answer is
//! what the daemon shows on `arcctl classify`, so `arcctl exec` (which
//! resolves through this function) must not replace it with another UNKNOWN
//! reason or class. Any other script name is not a lane C form: it keeps the
//! previous route, unresolved and without a lane C issue, and the registry
//! does not claim it, so `arcctl classify` neither re-captures nor replaces
//! the daemon's answer for it (managed_exec `closing_locality`).
use crate::{
    scripts::{
        MetadataError, MetadataFingerprint, MetadataStats, PackageMetadata, PackageSnapshot,
        ScriptIssue,
    },
    EndpointContext, EndpointFact, EndpointKind, JobClass as C, Reason as R,
};
use std::{collections::BTreeMap, ffi::OsString, path::Path};

const NOW: u64 = 1_000_000;

struct Memory(BTreeMap<String, String>);
impl PackageMetadata for Memory {
    fn package(
        &mut self,
        _: &Path,
        budget: &mut MetadataStats,
    ) -> Result<PackageSnapshot, MetadataError> {
        budget.lookup()?;
        Ok(PackageSnapshot {
            package_dir: "/project".into(),
            scripts: self.0.clone(),
            fingerprint: MetadataFingerprint {
                bytes: 1,
                sha256: [0; 32],
            },
        })
    }
    fn revalidate(
        &mut self,
        _: &[PackageSnapshot],
        _: &mut MetadataStats,
    ) -> Result<(), MetadataError> {
        unreachable!("pure analysis does not revalidate")
    }
}

fn context(pnpm_literal: Option<&str>) -> EndpointContext {
    let mut facts = vec![EndpointFact {
        kind: EndpointKind::CiHost,
        selector: "gh".into(),
        endpoints: vec!["https://github.com".into()],
    }];
    if let Some(name) = pnpm_literal {
        facts.push(EndpointFact {
            kind: EndpointKind::PnpmScript,
            selector: name.into(),
            endpoints: vec!["cargo-build-gh-workflow-ci-v1".into()],
        });
    }
    EndpointContext {
        captured_at_ms: NOW,
        environment: BTreeMap::new(),
        facts,
    }
}

fn argv(command: &str) -> Vec<OsString> {
    command.split(' ').map(OsString::from).collect()
}

fn resolve(
    name: &str,
    body: &str,
    command: &str,
    context: &EndpointContext,
) -> crate::scripts::ScriptResolution {
    let mut memory = Memory(BTreeMap::from([(name.into(), body.into())]));
    crate::analyze_script_argv_with_context(
        &argv(command),
        Path::new("/project"),
        &mut memory,
        context,
        NOW,
    )
}

#[test]
fn runner_scripts_without_one_local_class_keep_the_endpoint_route_answer() {
    // The finite literal pnpm case: the endpoint route proves it MIXED, as a
    // shorthand and under any other script name.
    for name in ["build", "deploy"] {
        let literal = context(Some(name));
        let command = format!("pnpm run {name}");
        let shown = crate::classify_argv_with_context(&argv(&command), &literal, NOW);
        assert_eq!(
            (shown.classification, shown.reason),
            (C::Mixed, R::CompoundMixed),
            "{command}"
        );
        let body = "cargo build && gh workflow run ci.yml";
        let resolved = resolve(name, body, &command, &literal);
        assert_eq!(resolved.classification, shown, "{command}");
        assert_eq!(resolved.issue, None, "{command}");
    }

    // A remote leaf, an expansion and an unknown leaf under a shorthand:
    // the resolver's own refusal stays a diagnostic issue; the shown answer
    // is unchanged.
    let plain = context(None);
    let remote = "cargo build && gh workflow run ci.yml";
    let dynamic = "cargo build && $DEPLOY_STEP";
    for (name, body, command, issue) in [
        (
            "build",
            remote,
            "pnpm run build",
            Some(ScriptIssue::Unsupported),
        ),
        (
            "build",
            remote,
            "npm run build",
            Some(ScriptIssue::Unsupported),
        ),
        ("test", dynamic, "pnpm test", Some(ScriptIssue::Dynamic)),
        (
            "build",
            dynamic,
            "yarn run build",
            Some(ScriptIssue::Dynamic),
        ),
        ("build", "gh workflow run ci.yml", "npm run build", None),
        (
            "test",
            "echo hi",
            "npm test",
            Some(ScriptIssue::Unsupported),
        ),
    ] {
        let shown = crate::classify_argv_with_context(&argv(command), &plain, NOW);
        assert_eq!(shown.classification, C::Unknown, "{command}");
        let resolved = resolve(name, body, command, &plain);
        assert_eq!(resolved.classification, shown, "{command}: {body}");
        assert_eq!(resolved.issue, issue, "{command}: {body}");
    }

    // Any other script name keeps the previous route: the syntax and
    // endpoint answer, with no lane C issue, whatever its leaves are.
    for body in [remote, dynamic, "vite build"] {
        for command in ["pnpm run deploy", "npm run deploy", "yarn run deploy"] {
            let shown = crate::classify_argv_with_context(&argv(command), &plain, NOW);
            let resolved = resolve("deploy", body, command, &plain);
            assert_eq!(resolved.classification, shown, "{command}: {body}");
            assert_eq!(resolved.issue, None, "{command}: {body}");
        }
    }

    // A shorthand with one local class resolves by its leaf.
    let local = resolve("build", "vite build", "pnpm run build", &plain);
    assert_eq!(
        (
            local.classification.classification,
            local.classification.reason
        ),
        (C::Build, R::BunScriptBuild)
    );
}
