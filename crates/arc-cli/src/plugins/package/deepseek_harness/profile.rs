//! Byte-exact registration of `arc-dsh-bundle` in a DeepSeek Harness
//! profile manifest's `dsh.profile.bundles` list.
//!
//! A missing manifest is created as [`created`]; uninstall deletes the
//! file only when it still holds exactly those bytes. An existing user
//! manifest is never re-encoded: the install splices one fixed fragment
//! into the text and changes no other byte, and the uninstall cuts that
//! fragment out again, so an untouched file returns to its original bytes.
//!
//! The fragments are chosen so that no splice into a user file can
//! produce the created bytes, which is how uninstall tells the two apart
//! without any state outside the file:
//! - an element appended to a non-empty list is `, "arc-dsh-bundle"`
//!   (the created file separates elements with a newline);
//! - an element put into an empty list follows its `[` directly;
//! - a container ARC adds is written in its own inline form
//!   ([`BUNDLES`], [`PROFILE`], [`DSH`]), always opening with `{ "` or
//!   `[ "`, while every fragment spliced into a user container starts
//!   right after that container's own bracket or last member.
//!
//! A manifest that already selects `arc-dsh-bundle` is refused, so the
//! uninstall never removes a selection the install did not add.
use serde_json::{json, Value};

use super::{BASE, NAME};

/// The list ARC adds when the profile has none.
const BUNDLES: &str = "[ \"arc-dsh-bundle\" ]";
/// The `profile` object ARC adds when `dsh` has none.
const PROFILE: &str = "{ \"bundles\": [ \"arc-dsh-bundle\" ] }";
/// The `dsh` object ARC adds when the manifest has none.
const DSH: &str = "{ \"profile\": { \"bundles\": [ \"arc-dsh-bundle\" ] } }";
/// The path to the list, outermost first, with the inline form ARC writes
/// for each missing level.
const PATH: [(&str, &str); 3] = [("dsh", DSH), ("profile", PROFILE), ("bundles", BUNDLES)];

const MALFORMED: &str = "The DeepSeek Harness profile manifest is not one valid JSON object. \
Nothing was written.";

/// The manifest ARC creates for the dedicated profile: a base-backed
/// selection with no published identity (`Partial<DshPackageManifest>`),
/// sorted keys, two-space indent and a trailing newline.
pub(super) fn created() -> Vec<u8> {
    let value = json!({ "private": true, "dsh": { "profile": { "bundles": [BASE, NAME] } } });
    let mut bytes = serde_json::to_vec_pretty(&value).expect("a manifest encodes");
    bytes.push(b'\n');
    bytes
}

/// The install edit: `previous` with ARC's bundle selected.
pub(super) fn install(previous: Option<&[u8]>, path: &str) -> Result<Vec<u8>, String> {
    let Some(bytes) = previous else {
        return Ok(created());
    };
    check(bytes, path)?;
    let mut parent = root(bytes)?;
    for (level, (key, inline)) in PATH.into_iter().enumerate() {
        let Some(member) = parent.member(key) else {
            // Add the missing level with every deeper level, inline.
            let fragment = format!("{}: {inline}", quoted(key));
            return Ok(match parent.items.last() {
                None => splice(bytes, parent.open + 1, &fragment),
                Some(last) => splice(bytes, last.end, &format!(", {fragment}")),
            });
        };
        let value = node(bytes, member.value_start)?;
        let expected = if level + 1 == PATH.len() { b'[' } else { b'{' };
        if value.kind != expected {
            return Err(format!(
                "The DeepSeek Harness profile manifest {path} has a {} that is not {}. \
Nothing was written.",
                PATH[..=level]
                    .iter()
                    .map(|(key, _)| *key)
                    .collect::<Vec<_>>()
                    .join("."),
                if expected == b'[' {
                    "a list"
                } else {
                    "an object"
                }
            ));
        }
        parent = value;
    }
    let element = quoted(NAME);
    Ok(match parent.items.last() {
        None => splice(bytes, parent.open + 1, &element),
        Some(last) => splice(bytes, last.end, &format!(", {element}")),
    })
}

/// The uninstall edit: `None` deletes the file ARC created; otherwise the
/// manifest without ARC's selection.
pub(super) fn uninstall(current: &[u8]) -> Result<Option<Vec<u8>>, String> {
    if current == created().as_slice() {
        return Ok(None);
    }
    let mut parent = root(current)?;
    let mut owner = None;
    for (key, inline) in PATH {
        let Some(index) = parent.position(key) else {
            return Ok(Some(current.to_vec()));
        };
        let member = &parent.items[index];
        let text = &current[member.value_start..member.end];
        if text == inline.as_bytes() {
            // ARC added this level: cut the whole member.
            return Ok(Some(cut(current, &parent, index)));
        }
        let value = node(current, member.value_start)?;
        owner = Some(value.kind);
        parent = value;
    }
    if owner != Some(b'[') {
        return Ok(Some(current.to_vec()));
    }
    let element = quoted(NAME);
    match parent
        .items
        .iter()
        .rposition(|item| &current[item.value_start..item.end] == element.as_bytes())
    {
        Some(index) => Ok(Some(cut(current, &parent, index))),
        None => Ok(Some(current.to_vec())),
    }
}

/// Refuse a manifest that is not a JSON object or already selects ARC.
fn check(bytes: &[u8], path: &str) -> Result<(), String> {
    let Ok(Value::Object(manifest)) = serde_json::from_slice::<Value>(bytes) else {
        return Err(MALFORMED.into());
    };
    let selected = manifest
        .get("dsh")
        .and_then(|dsh| dsh.get("profile"))
        .and_then(|profile| profile.get("bundles"))
        .and_then(Value::as_array)
        .is_some_and(|bundles| bundles.contains(&json!(NAME)));
    if selected {
        return Err(format!(
            "PLUGINS_INSTALL_PRESENT\nThe DeepSeek Harness profile manifest {path} already selects \
{NAME} in dsh.profile.bundles, but ARC's bundle is not installed. Remove {NAME} from that list \
(or delete the file if ARC created it), then run the install again. Nothing was written."
        ));
    }
    Ok(())
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).expect("a string encodes")
}

fn splice(bytes: &[u8], at: usize, fragment: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + fragment.len());
    out.extend_from_slice(&bytes[..at]);
    out.extend_from_slice(fragment.as_bytes());
    out.extend_from_slice(&bytes[at..]);
    out
}

/// `bytes` without item `index` of `container` and one separator: the text
/// from the previous item's end (an appended item), else up to the next
/// item's start (a first item), else the item alone.
fn cut(bytes: &[u8], container: &Node, index: usize) -> Vec<u8> {
    let item = &container.items[index];
    let (start, end) = if index > 0 {
        (container.items[index - 1].end, item.end)
    } else if let Some(next) = container.items.get(1) {
        (item.start, next.start)
    } else {
        (item.start, item.end)
    };
    let mut out = bytes[..start].to_vec();
    out.extend_from_slice(&bytes[end..]);
    out
}

/// One object member or list element: where it starts (the key of a
/// member), where its value starts and where it ends.
struct Item {
    key: Option<String>,
    start: usize,
    value_start: usize,
    end: usize,
}

/// One object or list in the text.
struct Node {
    kind: u8,
    open: usize,
    items: Vec<Item>,
}

impl Node {
    /// The last member named `key`, as serde_json resolves duplicates.
    fn position(&self, key: &str) -> Option<usize> {
        self.items
            .iter()
            .rposition(|item| item.key.as_deref() == Some(key))
    }

    fn member(&self, key: &str) -> Option<&Item> {
        self.position(key).map(|index| &self.items[index])
    }
}

fn root(bytes: &[u8]) -> Result<Node, String> {
    let open = skip_ws(bytes, 0);
    let node = node(bytes, open)?;
    if node.kind != b'{' {
        return Err(MALFORMED.into());
    }
    Ok(node)
}

fn skip_ws(bytes: &[u8], mut index: usize) -> usize {
    while bytes
        .get(index)
        .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
    {
        index += 1;
    }
    index
}

/// The index after the string that starts at `index`.
fn string_end(bytes: &[u8], mut index: usize) -> Result<usize, String> {
    index += 1;
    while let Some(&byte) = bytes.get(index) {
        index += 1;
        match byte {
            b'\\' => index += 1,
            b'"' => return Ok(index),
            _ => {}
        }
    }
    Err(MALFORMED.into())
}

/// The index after the value that starts at `index`.
fn value_end(bytes: &[u8], index: usize) -> Result<usize, String> {
    match bytes.get(index) {
        Some(b'"') => string_end(bytes, index),
        Some(b'{' | b'[') => {
            let mut depth = 0usize;
            let mut at = index;
            while let Some(&byte) = bytes.get(at) {
                match byte {
                    b'"' => {
                        at = string_end(bytes, at)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok(at + 1);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
            Err(MALFORMED.into())
        }
        Some(_) => {
            let mut at = index;
            while bytes
                .get(at)
                .is_some_and(|b| !matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r'))
            {
                at += 1;
            }
            Ok(at)
        }
        None => Err(MALFORMED.into()),
    }
}

/// The object or list whose opening bracket is at `open`, with its items;
/// any other value is a node of that kind with no items.
fn node(bytes: &[u8], open: usize) -> Result<Node, String> {
    let kind = *bytes.get(open).ok_or(MALFORMED)?;
    let close = match kind {
        b'{' => b'}',
        b'[' => b']',
        _ => {
            return Ok(Node {
                kind,
                open,
                items: Vec::new(),
            })
        }
    };
    let mut items = Vec::new();
    let mut at = skip_ws(bytes, open + 1);
    if bytes.get(at) == Some(&close) {
        return Ok(Node { kind, open, items });
    }
    loop {
        let start = at;
        let key = if kind == b'{' {
            if bytes.get(at) != Some(&b'"') {
                return Err(MALFORMED.into());
            }
            let key_end = string_end(bytes, at)?;
            let key: String =
                serde_json::from_slice(&bytes[at..key_end]).map_err(|_| MALFORMED.to_owned())?;
            at = skip_ws(bytes, key_end);
            if bytes.get(at) != Some(&b':') {
                return Err(MALFORMED.into());
            }
            at = skip_ws(bytes, at + 1);
            Some(key)
        } else {
            None
        };
        let value_start = at;
        let end = value_end(bytes, at)?;
        items.push(Item {
            key,
            start,
            value_start,
            end,
        });
        at = skip_ws(bytes, end);
        match bytes.get(at) {
            Some(b',') => at = skip_ws(bytes, at + 1),
            Some(byte) if *byte == close => return Ok(Node { kind, open, items }),
            _ => return Err(MALFORMED.into()),
        }
    }
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
