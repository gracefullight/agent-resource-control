//! ARC's row in the DeepSeek Harness home patch layer
//! `$DSH_HOME/cordis.patch.yml` (docs/user/develop/basic/publish.md, "The
//! loading order": a YAML array of patch operations, applied to every
//! profile after its bundles and its own `cordis.patch.yml`).
//!
//! ARC appends one delimited block holding a single `insert` of its plugin
//! by absolute path (docs/user/develop/basic/index.md, "Register it in
//! cordis.yml"), and removes exactly that block on uninstall. The block's
//! first line records whether ARC created the file or added a newline before
//! the block, so uninstall restores the user's bytes exactly. Only a file
//! that is absent, blank, comment-only or a YAML block sequence at column 0
//! is appended to; anything else is refused unchanged.
const BEGIN: &str = "# >>> ARC DeepSeek Harness guard. Undo: arcctl hooks uninstall deepseek-harness --scope user. arc-state=";
const END: &str = "# <<< ARC DeepSeek Harness guard\n";
/// The Cordis row id of ARC's plugin.
pub(crate) const ROW: &str = "arc-guard";

const NOT_A_SEQUENCE: &str = "The DeepSeek Harness patch file is not a YAML block sequence, so ARC cannot add its row without rewriting it; nothing was written.";
const AMBIGUOUS: &str = "The DeepSeek Harness patch file holds more than one ARC block; remove the extra copies, then retry. Nothing was written.";
const DAMAGED: &str = "The ARC block in the DeepSeek Harness patch file is incomplete; restore or remove it, then retry. Nothing was written.";
const UNSAFE_PATH: &str =
    "The ARC plugin path cannot be written into the DeepSeek Harness patch file.";

/// How the block joined the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// ARC created the file.
    Created,
    /// ARC appended to a file that ended with a newline, or was empty.
    Appended,
    /// ARC added a newline before the block.
    Newline,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Appended => "appended",
            Self::Newline => "newline",
        }
    }
    fn parse(text: &str) -> Option<Self> {
        [Self::Created, Self::Appended, Self::Newline]
            .into_iter()
            .find(|state| state.as_str() == text)
    }
}

/// ARC's block, located in the file.
struct Found {
    start: usize,
    end: usize,
    state: State,
    plugin: String,
}

fn block(state: State, plugin: &str) -> Result<String, &'static str> {
    if plugin.contains(['\n', '\r']) || !plugin.starts_with('/') {
        return Err(UNSAFE_PATH);
    }
    Ok(format!(
        "{BEGIN}{}\n- insert:\n    - id: {ROW}\n      name: '{}'\n{END}",
        state.as_str(),
        plugin.replace('\'', "''")
    ))
}

fn find(text: &str) -> Result<Option<Found>, &'static str> {
    let starts: Vec<usize> = text
        .match_indices(BEGIN)
        .map(|(index, _)| index)
        .filter(|&index| index == 0 || text.as_bytes()[index - 1] == b'\n')
        .collect();
    let start = match starts.as_slice() {
        [] => return Ok(None),
        [one] => *one,
        _ => return Err(AMBIGUOUS),
    };
    let rest = &text[start + BEGIN.len()..];
    let (state, body) = rest.split_once('\n').ok_or(DAMAGED)?;
    let state = State::parse(state).ok_or(DAMAGED)?;
    let end = body.find(END).ok_or(DAMAGED)?;
    let plugin = body[..end]
        .lines()
        .find_map(|line| line.strip_prefix("      name: '")?.strip_suffix('\''))
        .ok_or(DAMAGED)?
        .replace("''", "'");
    let end = start + BEGIN.len() + rest.len() - body.len() + end + END.len();
    if block(state, &plugin)? != text[start..end] {
        return Err(DAMAGED);
    }
    Ok(Some(Found {
        start,
        end,
        state,
        plugin,
    }))
}

/// Whether ARC may append a block sequence item to `text`.
fn appendable(text: &str) -> bool {
    text.lines()
        .map(str::trim_end)
        .find(|line| !line.trim_start().is_empty() && !line.trim_start().starts_with('#'))
        .is_none_or(|line| line == "-" || line.starts_with("- "))
}

/// The file's bytes with ARC's row for `plugin`; `None` means unchanged.
pub(crate) fn install(previous: Option<&[u8]>, plugin: &str) -> Result<Vec<u8>, &'static str> {
    let Some(previous) = previous else {
        return Ok(block(State::Created, plugin)?.into_bytes());
    };
    let text = std::str::from_utf8(previous).map_err(|_| NOT_A_SEQUENCE)?;
    if let Some(found) = find(text)? {
        let mut updated = text[..found.start].to_owned();
        updated.push_str(&block(found.state, plugin)?);
        updated.push_str(&text[found.end..]);
        return Ok(updated.into_bytes());
    }
    if !appendable(text) {
        return Err(NOT_A_SEQUENCE);
    }
    let state = if text.is_empty() || text.ends_with('\n') {
        State::Appended
    } else {
        State::Newline
    };
    let mut updated = text.to_owned();
    if state == State::Newline {
        updated.push('\n');
    }
    updated.push_str(&block(state, plugin)?);
    Ok(updated.into_bytes())
}

/// The remaining bytes (`None`: remove the file ARC created) and the plugin
/// path the removed row named.
pub(crate) type Removed = (Option<Vec<u8>>, String);

/// The file's bytes without ARC's row (`None`: remove the file ARC created),
/// and the plugin path the row named; `Ok(None)` when there is no row.
pub(crate) fn uninstall(previous: &[u8]) -> Result<Option<Removed>, &'static str> {
    let text = std::str::from_utf8(previous).map_err(|_| DAMAGED)?;
    let Some(found) = find(text)? else {
        return Ok(None);
    };
    let mut head = &text[..found.start];
    if found.state == State::Newline {
        head = head.strip_suffix('\n').unwrap_or(head);
    }
    let remaining = format!("{head}{}", &text[found.end..]);
    let bytes =
        (!(found.state == State::Created && remaining.is_empty())).then(|| remaining.into_bytes());
    Ok(Some((bytes, found.plugin)))
}

/// The plugin path and 1-based sequence position of ARC's row, read only.
pub(crate) fn installed(bytes: &[u8]) -> Result<Option<(String, u32)>, &'static str> {
    let text = std::str::from_utf8(bytes).map_err(|_| DAMAGED)?;
    Ok(find(text)?.map(|found| {
        let before = text[..found.start]
            .lines()
            .filter(|line| line.starts_with('-'))
            .count();
        (found.plugin, u32::try_from(before + 1).unwrap_or(u32::MAX))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLUGIN: &str = "/home/u/.dsh/arc-guard/it's.mjs";

    #[test]
    fn install_then_uninstall_restores_every_starting_form() {
        let user = "# my overrides\n- insert:\n    - id: hello\n      name: dsh-hello-plugin\n";
        for start in [
            None,
            Some(""),
            Some(user),
            Some(user.trim_end()),
            Some("# only a comment"),
        ] {
            let written = install(start.map(str::as_bytes), PLUGIN).unwrap();
            let text = String::from_utf8(written.clone()).unwrap();
            assert!(
                text.contains(
                    "    - id: arc-guard\n      name: '/home/u/.dsh/arc-guard/it''s.mjs'\n"
                ),
                "{text}"
            );
            assert_eq!(installed(&written).unwrap().unwrap().0, PLUGIN);
            // Reinstalling keeps one block.
            assert_eq!(install(Some(&written), PLUGIN).unwrap(), written);
            let (restored, plugin) = uninstall(&written).unwrap().unwrap();
            assert_eq!(plugin, PLUGIN);
            assert_eq!(restored.as_deref(), start.map(str::as_bytes), "{start:?}");
        }
        let position = installed(&install(Some(user.as_bytes()), PLUGIN).unwrap())
            .unwrap()
            .unwrap()
            .1;
        assert_eq!(position, 2);
        assert_eq!(uninstall(user.as_bytes()).unwrap().map(|(_, p)| p), None);
    }

    #[test]
    fn a_file_arc_cannot_append_to_is_refused() {
        for other in ["[]\n", "insert: {}\n", "  - indented\n"] {
            assert_eq!(
                install(Some(other.as_bytes()), PLUGIN),
                Err(NOT_A_SEQUENCE),
                "{other}"
            );
        }
        let once = String::from_utf8(install(None, PLUGIN).unwrap()).unwrap();
        assert_eq!(
            install(Some(format!("{once}{once}").as_bytes()), PLUGIN),
            Err(AMBIGUOUS)
        );
        let damaged = once.replace("      name: '", "      name: \"");
        assert_eq!(uninstall(damaged.as_bytes()).map(|_| ()), Err(DAMAGED));
        assert_eq!(install(None, "relative.mjs"), Err(UNSAFE_PATH));
    }
}
