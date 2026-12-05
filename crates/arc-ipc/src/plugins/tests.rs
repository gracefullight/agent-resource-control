//! Closed wire shapes and bounds of `plugins.catalogue.v1`.
use super::*;
use serde_json::json;

#[test]
fn request_carries_only_an_optional_bounded_absolute_project_root() {
    for valid in [
        json!({}),
        json!({"project_root": null}),
        json!({"project_root": "/w/p"}),
    ] {
        assert!(decode_request(&valid).is_ok(), "{valid}");
    }
    let long = format!("/{}", "a".repeat(MAX_PROJECT_ROOT_BYTES));
    for invalid in [
        json!({"project_root": "relative"}),
        json!({"project_root": "/a/../b"}),
        json!({"project_root": "/a\u{0}b"}),
        json!({"project_root": long}),
        json!({"project_root": "/p", "home": "/h"}),
        json!([]),
    ] {
        assert_eq!(
            decode_request(&invalid),
            Err(crate::ERROR_INVALID_REQUEST),
            "{invalid}"
        );
    }
}

#[test]
fn report_names_each_vendor_once_in_fixed_order_with_distinct_detection_states() {
    let report = typescript::sample_report();
    let wire = json!(report);
    assert_eq!(decode_report(&wire), Ok(report.clone()));
    let ids: Vec<_> = wire["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["descriptor"]["vendor_id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        ids,
        [
            "claude-code",
            "codex",
            "cursor",
            "antigravity",
            "grok-build",
            "kiro",
            "qwen-code",
            "deepseek-harness",
            "pi",
            "command-code",
            "opencode"
        ]
    );
    assert_eq!(
        wire["vendors"][0]["detections"],
        json!([{"state":"not_installed","scope":"global"},
            {"state":"installed","scope":"user","version":"1.2.3",
             "location":"/fixture/home/.local/bin/tool"},
            {"state":"unavailable","scope":"project","reason":"project_scope_not_requested"}])
    );
    assert_eq!(
        wire["vendors"][0]["enabled"],
        json!({"availability":"unavailable","reason":"not observed by ARC"})
    );
    let mutate = |change: &dyn Fn(&mut PluginCatalogueReport)| {
        let mut changed = report.clone();
        change(&mut changed);
        decode_report(&json!(changed))
    };
    let rejected = [
        mutate(&|r| r.vendors.swap(0, 1)),
        mutate(&|r| {
            r.vendors.pop();
        }),
        mutate(&|r| r.schema_version = 2),
        mutate(&|r| r.vendors[0].descriptor.display_name = "Claude".into()),
        mutate(&|r| r.vendors[0].detections.reverse()),
        mutate(&|r| {
            r.vendors[1].detections = vec![Detection::Unavailable {
                scope: Scope::User,
                reason: UnavailableReason::ProjectScopeNotRequested,
            }]
        }),
        mutate(&|r| {
            r.vendors[2].descriptor.marketplace_link = Some(MarketplaceLink {
                url: "http://example.invalid".into(),
                source: "https://example.invalid".into(),
            })
        }),
        mutate(&|r| r.vendors[3].descriptor.adapter_version = Some("v1".into())),
    ];
    for result in rejected {
        assert_eq!(result, Err(crate::ERROR_INVALID_REQUEST));
    }
    let mut extra = wire.clone();
    extra["vendors"][0]["descriptor"]["vendor_surface"] = json!("cli");
    assert_eq!(decode_report(&extra), Err(crate::ERROR_INVALID_REQUEST));
}

/// `plugins.catalogue.info.v1`: the default reply carries no `info` key, so
/// the protocol-1 closed decoder is unaffected; an info reply validates the
/// call to action against the adapter, and a no-adapter vendor is never
/// given an install command or an ARC-tested OS.
#[test]
fn catalogue_info_is_absent_by_default_and_bound_to_the_adapter() {
    let default = json!(typescript::sample_report());
    assert!(default["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["descriptor"].get("info").is_none()));
    assert!(!decode_request(&json!({"project_root": null}))
        .unwrap()
        .wants_info());
    assert!(decode_request(&json!({"catalogue_info": true}))
        .unwrap()
        .wants_info());
    assert_eq!(
        decode_request(&json!({"catalogue_info": "yes"})),
        Err(crate::ERROR_INVALID_REQUEST)
    );
    let report = typescript::sample_info_report();
    assert_eq!(decode_report(&json!(report)), Ok(report.clone()));
    let mutate = |index: usize, change: &dyn Fn(&mut CatalogueInfo)| {
        let mut changed = report.clone();
        change(changed.vendors[index].descriptor.info.as_mut().unwrap());
        decode_report(&json!(changed))
    };
    let install = |info: &mut CatalogueInfo| {
        info.call_to_action = CallToAction {
            kind: CallToActionKind::InstallCommand,
            text: "arcctl hooks install kiro --scope user".into(),
        }
    };
    for rejected in [
        mutate(5, &install),
        mutate(5, &|i| {
            i.call_to_action.text = "Run arcctl to install.".into()
        }),
        mutate(5, &|i| i.arc_tested_os = vec![OsName::Macos]),
        mutate(0, &|i| i.call_to_action.kind = CallToActionKind::NoAdapter),
        mutate(0, &|i| i.call_to_action.text = "Install it.".into()),
        mutate(0, &|i| i.arc_tested_os = vec![OsName::Windows]),
        mutate(1, &|i| i.vendor_os = vec![OsName::Linux, OsName::Linux]),
        mutate(2, &|i| i.summary = String::new()),
    ] {
        assert_eq!(rejected, Err(crate::ERROR_INVALID_REQUEST));
    }
}

#[test]
fn health_report_names_every_switchable_vendor_once_and_bounds_warnings() {
    let report = typescript::sample_health();
    assert!(report.is_valid());
    assert_eq!(
        report.vendors.iter().map(|v| v.vendor).collect::<Vec<_>>(),
        switch::SWITCHABLE
    );
    let mut short = report.clone();
    short.vendors.pop();
    assert!(!short.is_valid());
    let mut doubled = report.clone();
    doubled.vendors.push(doubled.vendors[0].clone());
    assert!(!doubled.is_valid());
    let mut reordered = report.clone();
    reordered.vendors.swap(0, 1);
    assert!(!reordered.is_valid());
    let mut backwards = report.clone();
    backwards.vendors[0].override_warnings[0].overriding_position = 1;
    assert!(!backwards.is_valid());
    let wire = json!(report);
    assert_eq!(wire["vendors"][2]["health"], json!({"state": "off"}));
    assert_eq!(
        wire["vendors"][1]["health"]["failed_step"],
        json!("execute_path")
    );
}
