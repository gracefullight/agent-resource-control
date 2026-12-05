//! Byte-exact registration of one `"key": value` member inside a top-level
//! object member of a JSON settings file, for the Claude Code package's
//! `extraKnownMarketplaces` and `enabledPlugins` entries.
//!
//! The install inserts a fixed fragment right after an opening brace and
//! changes no other byte; the uninstall finds that exact fragment where the
//! install put it and deletes it, so an untouched file returns to its
//! original bytes. When the user or the vendor edited the file in between,
//! only ARC's member is cut out of the text (its neighbours, whitespace and
//! number lexemes stay as they are).
//!
//! Whether ARC created the file is decided by the install-time state, never
//! by what is left after removal: a user file that already held only
//! `{\n}\n` stays. A file absent at install is written in the
//! [`Style::Created`] layout (tab indented), and an insert into an existing
//! file always writes the [`Style::Added`] layout (space indented), so the
//! created bytes are outside the image of every insert into a file that
//! existed. The caller deletes the file only when its bytes still equal
//! that created text exactly; [`remove`] itself never deletes.
use serde_json::Value;

/// The base an absent file starts from.
const BASE: &[u8] = b"{\n}\n";

/// The indentation of ARC's fragments: `Created` only for a file that was
/// absent at install, `Added` for every insert into an existing file.
#[derive(Clone, Copy)]
pub(crate) enum Style {
    Added,
    Created,
}

impl Style {
    /// The parent member's and the inner member's indentation.
    fn indent(self) -> (&'static str, &'static str) {
        match self {
            Style::Added => ("  ", "    "),
            Style::Created => ("\t", "\t\t"),
        }
    }
}

/// One object in the text: its braces and members, in order.
struct Object {
    open: usize,
    members: Vec<Entry>,
}

struct Entry {
    key: String,
    start: usize,
    value_start: usize,
    end: usize,
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).expect("a string encodes")
}

/// The member inside the parent object.
fn inner(style: Style, key: &str, value: &str) -> String {
    format!("\n{}{}: {value}", style.indent().1, quoted(key))
}

/// The parent member ARC creates when the file has none.
fn outer(style: Style, parent: &str, key: &str, value: &str) -> String {
    let pad = style.indent().0;
    format!(
        "\n{pad}{}: {{{}\n{pad}}}",
        quoted(parent),
        inner(style, key, value)
    )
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

const MALFORMED: &str = "The settings file is not one valid JSON object. Nothing was written.";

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

/// The object whose `{` is at `open`.
fn object(bytes: &[u8], open: usize) -> Result<Object, String> {
    if bytes.get(open) != Some(&b'{') {
        return Err(MALFORMED.into());
    }
    let mut members = Vec::new();
    let mut at = skip_ws(bytes, open + 1);
    if bytes.get(at) == Some(&b'}') {
        return Ok(Object { open, members });
    }
    loop {
        let start = at;
        let key_end = string_end(bytes, start)?;
        let key: String =
            serde_json::from_slice(&bytes[start..key_end]).map_err(|_| MALFORMED.to_owned())?;
        at = skip_ws(bytes, key_end);
        if bytes.get(at) != Some(&b':') {
            return Err(MALFORMED.into());
        }
        let value_start = skip_ws(bytes, at + 1);
        let end = value_end(bytes, value_start)?;
        members.push(Entry {
            key,
            start,
            value_start,
            end,
        });
        at = skip_ws(bytes, end);
        match bytes.get(at) {
            Some(b',') => at = skip_ws(bytes, at + 1),
            Some(b'}') => return Ok(Object { open, members }),
            _ => return Err(MALFORMED.into()),
        }
    }
}

/// The top-level object, after a full JSON parse proved the text valid.
fn top(bytes: &[u8]) -> Result<Object, String> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(_)) => object(bytes, skip_ws(bytes, 0)),
        _ => Err(MALFORMED.into()),
    }
}

/// The single top-level member `parent`; a repeated key is refused.
fn find<'a>(object: &'a Object, parent: &str) -> Result<Option<&'a Entry>, String> {
    let mut found = object.members.iter().filter(|entry| entry.key == parent);
    let first = found.next();
    if found.next().is_some() {
        return Err(format!(
            "The settings file repeats the key {parent}. Remove the duplicate, then retry. Nothing was written."
        ));
    }
    Ok(first)
}

fn splice(bytes: &[u8], at: usize, remove: usize, insert: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + insert.len());
    out.extend_from_slice(&bytes[..at]);
    out.extend_from_slice(insert.as_bytes());
    out.extend_from_slice(&bytes[at + remove..]);
    out
}

/// Insert `"key": value` (compact JSON `value`) into the top-level object
/// member `parent`, creating the member, or the file (`None`), as needed,
/// with the fragments in `style`.
pub(crate) fn insert(
    bytes: Option<&[u8]>,
    style: Style,
    parent: &str,
    key: &str,
    value: &str,
) -> Result<Vec<u8>, String> {
    let bytes = bytes.unwrap_or(BASE);
    let root = top(bytes)?;
    let Some(entry) = find(&root, parent)? else {
        let comma = if root.members.is_empty() { "" } else { "," };
        let text = format!("{}{comma}", outer(style, parent, key, value));
        return Ok(splice(bytes, root.open + 1, 0, &text));
    };
    let Ok(inside) = object(bytes, entry.value_start) else {
        return Err(format!(
            "{parent} in the settings file is not an object. Fix it, then retry. Nothing was written."
        ));
    };
    if inside.members.iter().any(|member| member.key == key) {
        return Err(format!(
            "The settings file already has {parent}.{key}. Remove that entry, or run arcctl plugins uninstall, then retry. Nothing was written."
        ));
    }
    let comma = if inside.members.is_empty() { "" } else { "," };
    let text = format!("{}{comma}", inner(style, key, value));
    Ok(splice(bytes, inside.open + 1, 0, &text))
}

/// Whether `bytes[at..]` is `fragment` followed by `,` (returned length
/// includes it) or by optional whitespace and `}`.
fn fragment_at(bytes: &[u8], at: usize, fragment: &str) -> Option<usize> {
    let rest = bytes.get(at..)?.strip_prefix(fragment.as_bytes())?;
    if rest.first() == Some(&b',') {
        return Some(fragment.len() + 1);
    }
    let next = skip_ws(rest, 0);
    (rest.get(next) == Some(&b'}')).then_some(fragment.len())
}

/// The length of ARC's fragment at `at`, in either style.
fn either_at(bytes: &[u8], at: usize, fragment: impl Fn(Style) -> String) -> Option<usize> {
    [Style::Added, Style::Created]
        .into_iter()
        .find_map(|style| fragment_at(bytes, at, &fragment(style)))
}

/// Remove ARC's `parent.key` member, in either style, and change no other
/// byte; absent members leave the bytes as they are. The file itself is
/// never deleted here: only the caller, from the install-time state, can.
pub(crate) fn remove(
    bytes: &[u8],
    parent: &str,
    key: &str,
    value: &str,
) -> Result<Vec<u8>, String> {
    let root = top(bytes)?;
    let after = root.open + 1;
    if let Some(length) = either_at(bytes, after, |style| outer(style, parent, key, value)) {
        return Ok(splice(bytes, after, length, ""));
    }
    let Some(entry) = find(&root, parent)? else {
        return Ok(bytes.to_vec());
    };
    let inside = object(bytes, entry.value_start)?;
    let after = inside.open + 1;
    Ok(
        if let Some(length) = either_at(bytes, after, |style| inner(style, key, value)) {
            splice(bytes, after, length, "")
        } else if let Some(index) = inside.members.iter().position(|m| m.key == key) {
            cut(bytes, &inside, index)
        } else {
            bytes.to_vec()
        },
    )
}

/// Cut member `index` with one adjacent comma out of `object`'s text.
fn cut(bytes: &[u8], object: &Object, index: usize) -> Vec<u8> {
    let members = &object.members;
    let (from, to) = if index + 1 < members.len() {
        (members[index].start, members[index + 1].start)
    } else if index > 0 {
        (members[index - 1].end, members[index].end)
    } else {
        (members[index].start, members[index].end)
    };
    splice(bytes, from, to - from, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALUE: &str = r#"{"source": {"source": "directory", "path": "/m"}}"#;

    fn register(original: Option<&[u8]>) -> (Vec<u8>, Vec<u8>) {
        let style = if original.is_some() {
            Style::Added
        } else {
            Style::Created
        };
        let one = insert(original, style, "enabledPlugins", "arc@arc-local", "true").unwrap();
        let two = insert(
            Some(&one),
            style,
            "extraKnownMarketplaces",
            "arc-local",
            VALUE,
        )
        .unwrap();
        (one, two)
    }

    fn round_trip(original: &[u8]) {
        let (one, two) = register(Some(original));
        let value: Value = serde_json::from_slice(&two).unwrap();
        assert_eq!(value["enabledPlugins"]["arc@arc-local"], true);
        assert_eq!(
            value["extraKnownMarketplaces"]["arc-local"]["source"]["path"],
            "/m"
        );
        let back = remove(&two, "extraKnownMarketplaces", "arc-local", VALUE).unwrap();
        assert_eq!(back, one);
        let back = remove(&one, "enabledPlugins", "arc@arc-local", "true").unwrap();
        assert_eq!(back, original);
    }

    #[test]
    fn insert_then_remove_restores_every_byte() {
        round_trip(b"{}");
        round_trip(b"{ }\n");
        // QA blocker 3: a user file that already held exactly the base an
        // absent file starts from is restored, not deleted.
        round_trip(BASE);
        round_trip(b"{\"model\":\"opus\",\"n\":1.50}");
        round_trip(
            b"{\n  \"enabledPlugins\": {\n    \"x@y\": false\n  },\n  \"z\": [1, {\"a\": \"}\"}]\n}\n",
        );
        round_trip(b"{\"extraKnownMarketplaces\": {}, \"enabledPlugins\": {}}");
        round_trip(b"{\n\t\"enabledPlugins\": {\n\t}\n}\n");
    }

    #[test]
    fn a_created_file_is_outside_every_insert_into_an_existing_file() {
        let (_, created) = register(None);
        assert!(created.starts_with(b"{\n\t\"extraKnownMarketplaces\": {\n\t\t\"arc-local\""));
        // Inserting into an existing file that equals the created text with
        // ARC's members removed never reproduces it.
        for existing in [
            BASE.to_vec(),
            b"{\n\t\"extraKnownMarketplaces\": {\n\t},\n\t\"enabledPlugins\": {\n\t}\n}\n".to_vec(),
        ] {
            let (_, added) = register(Some(&existing));
            assert_ne!(added, created);
        }
        // Removing ARC's members from the created file leaves the base.
        let one = remove(&created, "extraKnownMarketplaces", "arc-local", VALUE).unwrap();
        assert_eq!(
            remove(&one, "enabledPlugins", "arc@arc-local", "true").unwrap(),
            BASE
        );
    }

    #[test]
    fn an_edited_created_file_keeps_the_user_member_and_loses_only_arc_members() {
        let (_, created) = register(None);
        let text = String::from_utf8(created)
            .unwrap()
            .replacen('{', "{\"model\": \"opus\",", 1);
        // The user's member now precedes ARC's parents, so only ARC's
        // members are cut from them, and the caller keeps the file.
        let one = remove(
            text.as_bytes(),
            "extraKnownMarketplaces",
            "arc-local",
            VALUE,
        )
        .unwrap();
        let back = remove(&one, "enabledPlugins", "arc@arc-local", "true").unwrap();
        let value: Value = serde_json::from_slice(&back).unwrap();
        assert_eq!(
            value,
            serde_json::json!({"model": "opus", "extraKnownMarketplaces": {}, "enabledPlugins": {}})
        );
    }

    #[test]
    fn an_edited_file_loses_only_arc_members() {
        let one = insert(
            Some(b"{\"a\": 1}"),
            Style::Added,
            "enabledPlugins",
            "arc@arc-local",
            "true",
        )
        .unwrap();
        // The user turned the plugin off and added another one after it.
        let text = String::from_utf8(one).unwrap().replace(
            "\"arc@arc-local\": true",
            "\"arc@arc-local\": false, \"b@c\": true",
        );
        let back = remove(text.as_bytes(), "enabledPlugins", "arc@arc-local", "true").unwrap();
        let value: Value = serde_json::from_slice(&back).unwrap();
        assert_eq!(
            value,
            serde_json::json!({"a": 1, "enabledPlugins": {"b@c": true}})
        );
    }

    #[test]
    fn conflicts_and_malformed_files_are_refused() {
        let add =
            |bytes: &[u8], parent: &str| insert(Some(bytes), Style::Added, parent, "k", "true");
        let has = br#"{"enabledPlugins": {"arc@arc-local": true}}"#;
        assert!(insert(
            Some(has),
            Style::Added,
            "enabledPlugins",
            "arc@arc-local",
            "true"
        )
        .is_err());
        assert!(add(b"{\"enabledPlugins\": []}", "enabledPlugins").is_err());
        assert!(add(b"[]", "enabledPlugins").is_err());
        assert!(add(b"{\"a\": ", "enabledPlugins").is_err());
        let twice = br#"{"enabledPlugins": {}, "enabledPlugins": {}}"#;
        assert!(add(twice, "enabledPlugins").is_err());
        assert_eq!(
            remove(b"{\"a\": 1}", "enabledPlugins", "k", "true").unwrap(),
            b"{\"a\": 1}".to_vec()
        );
    }
}
