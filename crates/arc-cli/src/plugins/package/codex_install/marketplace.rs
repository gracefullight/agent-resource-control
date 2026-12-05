//! Byte-exact registration of ARC's entry in an existing Codex marketplace
//! file (QA blocker 1 of cycle `phase-2-packages-sdk`).
//!
//! The install inserts one fixed fragment and changes no other byte:
//! - with a `plugins` array, the compact entry `FRAG` (`FRAG,` before
//!   existing entries) right after its `[`;
//! - without one, the member `"plugins":[ FRAG]` (with `,` before existing
//!   members) right after the top-level `{`. The space after `[` keeps this
//!   form distinct from an entry inserted into a user's own empty array, so
//!   the uninstall can tell which of the two ARC wrote.
//!
//! The uninstall cuts exactly that fragment where the install put it, so an
//! untouched file returns to its original bytes. When the user or Codex
//! edited the file in between, only ARC's element is cut from the text;
//! neighbours, whitespace and number lexemes stay as they are. An install
//! output always contains the compact fragment, which the pretty file ARC
//! creates from nothing never does, so a user's file is never deleted.
use serde_json::Value;

const MALFORMED: &str = "is not one valid JSON object";

fn malformed(shown: &str) -> String {
    format!("{shown} {MALFORMED}; fix it and retry. Nothing was written.")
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
fn string_end(bytes: &[u8], mut index: usize) -> Option<usize> {
    index += 1;
    while let Some(&byte) = bytes.get(index) {
        index += 1;
        match byte {
            b'\\' => index += 1,
            b'"' => return Some(index),
            _ => {}
        }
    }
    None
}

/// The index after the value that starts at `index`.
fn value_end(bytes: &[u8], index: usize) -> Option<usize> {
    match bytes.get(index)? {
        b'"' => string_end(bytes, index),
        b'{' | b'[' => {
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
                            return Some(at + 1);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
            None
        }
        _ => {
            let mut at = index;
            while bytes
                .get(at)
                .is_some_and(|b| !matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r'))
            {
                at += 1;
            }
            Some(at)
        }
    }
}

/// One member of an object: its key and the span of its value.
struct Member {
    key: String,
    value: (usize, usize),
}

/// The members of the object whose `{` is at `open`.
fn members(bytes: &[u8], open: usize) -> Option<Vec<Member>> {
    let mut found = Vec::new();
    let mut at = skip_ws(bytes, open + 1);
    if bytes.get(at) == Some(&b'}') {
        return Some(found);
    }
    loop {
        let key_end = string_end(bytes, at)?;
        let key = serde_json::from_slice(&bytes[at..key_end]).ok()?;
        at = skip_ws(bytes, key_end);
        (bytes.get(at) == Some(&b':')).then_some(())?;
        let start = skip_ws(bytes, at + 1);
        let end = value_end(bytes, start)?;
        found.push(Member {
            key,
            value: (start, end),
        });
        at = skip_ws(bytes, end);
        match bytes.get(at)? {
            b',' => at = skip_ws(bytes, at + 1),
            b'}' => return Some(found),
            _ => return None,
        }
    }
}

/// The element spans of the array whose `[` is at `open`.
fn elements(bytes: &[u8], open: usize) -> Option<Vec<(usize, usize)>> {
    let mut found = Vec::new();
    let mut at = skip_ws(bytes, open + 1);
    if bytes.get(at) == Some(&b']') {
        return Some(found);
    }
    loop {
        let end = value_end(bytes, at)?;
        found.push((at, end));
        at = skip_ws(bytes, end);
        match bytes.get(at)? {
            b',' => at = skip_ws(bytes, at + 1),
            b']' => return Some(found),
            _ => return None,
        }
    }
}

/// The top-level object of a marketplace file.
struct Top {
    /// The index of its `{`.
    open: usize,
    /// Whether it has no member.
    empty: bool,
    /// The span of the last `plugins` value, when any (serde_json keeps
    /// the last duplicate too).
    plugins: Option<(usize, usize)>,
}

fn locate(bytes: &[u8]) -> Option<Top> {
    let open = skip_ws(bytes, 0);
    (bytes.get(open) == Some(&b'{')).then_some(())?;
    let found = members(bytes, open)?;
    let plugins = found
        .iter()
        .rev()
        .find(|member| member.key == "plugins")
        .map(|member| member.value);
    Some(Top {
        open,
        empty: found.is_empty(),
        plugins,
    })
}

fn splice(bytes: &[u8], at: usize, remove: usize, insert: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + insert.len());
    out.extend_from_slice(&bytes[..at]);
    out.extend_from_slice(insert.as_bytes());
    out.extend_from_slice(&bytes[at + remove..]);
    out
}

fn fragment(entry: &Value) -> String {
    serde_json::to_string(entry).expect("a JSON value encodes")
}

/// Add `entry` (named `name`) to the existing marketplace `bytes`.
pub(super) fn add(bytes: &[u8], entry: &Value, name: &str, shown: &str) -> Result<Vec<u8>, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|error| {
        format!("{shown} is not valid JSON ({error}); fix it and retry. Nothing was written.")
    })?;
    let object = value.as_object().ok_or_else(|| {
        format!("{shown} is not a JSON object; fix it and retry. Nothing was written.")
    })?;
    if let Some(list) = object.get("plugins") {
        let list = list.as_array().ok_or_else(|| {
            format!("{shown} has a plugins value that is not an array; fix it and retry. Nothing was written.")
        })?;
        if list.iter().any(|plugin| plugin["name"] == name) {
            return Err(format!(
                "PLUGINS_INSTALL_PRESENT\n{shown} already lists a plugin named {name}; remove that entry, or run arcctl plugins uninstall codex, and retry. Nothing was written."
            ));
        }
    }
    let Top {
        open,
        empty,
        plugins,
    } = locate(bytes).ok_or_else(|| malformed(shown))?;
    let frag = fragment(entry);
    Ok(match plugins {
        Some((start, _)) => {
            let empty = elements(bytes, start)
                .ok_or_else(|| malformed(shown))?
                .is_empty();
            let insert = if empty { frag } else { format!("{frag},") };
            splice(bytes, start + 1, 0, &insert)
        }
        None => {
            let comma = if empty { "" } else { "," };
            splice(bytes, open + 1, 0, &format!("\"plugins\":[ {frag}]{comma}"))
        }
    })
}

/// Remove `entry` from the installed marketplace `bytes`: the exact
/// fragment the install wrote, else ARC's element wherever it now is; the
/// bytes are returned unchanged when ARC's entry is gone.
pub(super) fn remove(bytes: &[u8], entry: &Value, shown: &str) -> Result<Vec<u8>, String> {
    let unreadable =
        || format!("{shown} is not one valid JSON object; fix it and retry. Nothing was changed.");
    serde_json::from_slice::<Value>(bytes).map_err(|_| unreadable())?;
    let Top { open, plugins, .. } = locate(bytes).ok_or_else(unreadable)?;
    let frag = fragment(entry);
    // The member ARC added to a file without a plugins array.
    let member = format!("\"plugins\":[ {frag}]");
    let after = &bytes[open + 1..];
    if after.starts_with(format!("{member},").as_bytes()) {
        return Ok(splice(bytes, open + 1, member.len() + 1, ""));
    }
    if after.starts_with(member.as_bytes())
        && bytes.get(skip_ws(bytes, open + 1 + member.len())) == Some(&b'}')
    {
        return Ok(splice(bytes, open + 1, member.len(), ""));
    }
    let Some((start, _)) = plugins else {
        return Ok(bytes.to_vec());
    };
    if bytes.get(start) != Some(&b'[') {
        return Ok(bytes.to_vec());
    }
    // The element ARC inserted right after the `[`.
    let inner = &bytes[start + 1..];
    if inner.starts_with(format!("{frag},").as_bytes()) {
        return Ok(splice(bytes, start + 1, frag.len() + 1, ""));
    }
    if inner.starts_with(frag.as_bytes())
        && bytes.get(skip_ws(bytes, start + 1 + frag.len())) == Some(&b']')
    {
        return Ok(splice(bytes, start + 1, frag.len(), ""));
    }
    // Edited since: cut ARC's element and one adjacent comma.
    let spans = elements(bytes, start).ok_or_else(unreadable)?;
    let ours = spans.iter().position(|&(from, to)| {
        serde_json::from_slice::<Value>(&bytes[from..to]).is_ok_and(|value| value == *entry)
    });
    let Some(index) = ours else {
        return Ok(bytes.to_vec());
    };
    let (from, to) = spans[index];
    let (cut_from, cut_to) = if let Some(&(next, _)) = spans.get(index + 1) {
        (from, next)
    } else if index > 0 {
        (spans[index - 1].1, to)
    } else {
        (from, to)
    };
    Ok(splice(bytes, cut_from, cut_to - cut_from, ""))
}
