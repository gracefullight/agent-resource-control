//! `plugins.catalogue.v1.list` against a real resident daemon started with a
//! cleared environment, its fixture HOME and the explicit PATH
//! `/usr/bin:/bin` (`runtime::Fixture::spawn_isolated`).
#![allow(dead_code)] // Each target uses the subset it needs.
use crate::runtime::{self, Fixture};
use arc_ipc::{plugins as wire, Request, Response};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// One catalogue request on a fresh authenticated connection.
pub fn list(fixture: &Fixture, project_root: Option<&str>) -> Response {
    let mut stream = runtime::connect(&fixture.socket);
    let mut request = Request::new("plugins-fixture", wire::OPERATION_LIST);
    request.payload = serde_json::json!({ "project_root": project_root });
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    assert_eq!(response.request_id, request.request_id);
    response
}

/// The validated record of a successful request.
pub fn report(fixture: &Fixture, project_root: Option<&str>) -> wire::PluginCatalogueReport {
    let response = list(fixture, project_root);
    assert!(response.error.is_none(), "{response:?}");
    wire::decode_report(&response.result.expect("catalogue record")).expect("valid record")
}

/// The isolated daemon's HOME.
pub fn daemon_home(fixture: &Fixture) -> PathBuf {
    fixture.root.join("daemon-home")
}

/// Every path and file content under `root`, to prove a read wrote nothing.
pub fn snapshot(root: &Path) -> BTreeSet<(PathBuf, Vec<u8>)> {
    let mut entries = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                pending.push(path.clone());
                entries.insert((path, Vec::new()));
            } else {
                let bytes = if meta.is_file() {
                    fs::read(&path).unwrap()
                } else {
                    Vec::new()
                };
                entries.insert((path, bytes));
            }
        }
    }
    entries
}
