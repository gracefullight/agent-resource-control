//! The one ledger-kind expression (conversation-cache contract, wave 1).
//!
//! Three nullable columns carry a ledger row's kind, one per vocabulary,
//! because SQLite cannot alter an existing CHECK: `ledger_kind` (`project`,
//! `docker`; 0015), `ledger_kind_ext` (`worktree`, `browser`, `process`;
//! 0016) and `ledger_kind_gc` (`conversation`, `cache`; 0017). At most one
//! is set; Process Reaper decision rows keep all three NULL and are never a
//! ledger row. Every reader filters through [`crate::ledger_kind!`] (indexed
//! by `idx_gc_ledger_all_kind_state`), and every insert writes
//! [`columns`]. Lanes never spell a column themselves.
use arc_ipc::sweep::SweepKind;

/// The coalesced kind of a `gc_operations` row as SQL text: unqualified, or
/// qualified by a table alias literal (`ledger_kind!("g")`). Usable inside
/// `concat!` for `const` statements.
#[macro_export]
macro_rules! ledger_kind {
    () => {
        "COALESCE(ledger_kind,ledger_kind_ext,ledger_kind_gc)"
    };
    ($alias:literal) => {
        concat!(
            "COALESCE(",
            $alias,
            ".ledger_kind,",
            $alias,
            ".ledger_kind_ext,",
            $alias,
            ".ledger_kind_gc)"
        )
    };
}

/// [`crate::ledger_kind!`] unqualified.
pub const EXPR: &str = crate::ledger_kind!();
/// [`crate::ledger_kind!`] for the conventional `g` alias.
pub const EXPR_G: &str = crate::ledger_kind!("g");

/// The column that stores `kind`.
pub const fn column(kind: SweepKind) -> &'static str {
    match kind {
        SweepKind::Project | SweepKind::Docker => "ledger_kind",
        SweepKind::Worktree | SweepKind::Browser | SweepKind::Process => "ledger_kind_ext",
        SweepKind::Conversation | SweepKind::Cache => "ledger_kind_gc",
    }
}

/// The values of (`ledger_kind`, `ledger_kind_ext`, `ledger_kind_gc`) for a
/// new row of `kind`: exactly one is set.
pub const fn columns(kind: SweepKind) -> [Option<&'static str>; 3] {
    let value = Some(kind.as_str());
    match kind {
        SweepKind::Project | SweepKind::Docker => [value, None, None],
        SweepKind::Worktree | SweepKind::Browser | SweepKind::Process => [None, value, None],
        SweepKind::Conversation | SweepKind::Cache => [None, None, value],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_column_and_the_expression_reads_all_three() {
        for kind in SweepKind::ALL {
            let set: Vec<_> = columns(kind).into_iter().flatten().collect();
            assert_eq!(set, [kind.as_str()], "{kind:?}");
        }
        assert_eq!(column(SweepKind::Cache), "ledger_kind_gc");
        assert_eq!(columns(SweepKind::Docker)[0], Some("docker"));
        assert_eq!(columns(SweepKind::Browser)[1], Some("browser"));
        assert_eq!(
            EXPR_G,
            "COALESCE(g.ledger_kind,g.ledger_kind_ext,g.ledger_kind_gc)"
        );
        assert!(["ledger_kind,", "ledger_kind_ext,", "ledger_kind_gc)"]
            .iter()
            .all(|c| EXPR.contains(c)));
    }
}
