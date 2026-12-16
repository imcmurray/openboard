//! 🔗 Links between work items: what the task panel's Links section lists and adds.
//!
//! A link joins two items (`blocks`, `relates`) or points an item at evidence outside the board: a
//! web address or a file path. Both items list a link between them; `blocks` reads "Blocked by" from
//! the other side.

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    Blocks,
    Relates,
    Evidence,
}

/// One link, as `item_links` sends it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Link {
    pub id: String,
    pub source_item: String,
    pub kind: LinkKind,
    #[serde(default)]
    pub target_item: Option<String>,
    #[serde(default)]
    pub target_ref: Option<String>,
    #[serde(default)]
    pub created_at: i64,
}

/// How a link reads from one item, in the order the panel lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Relation {
    BlockedBy,
    Blocks,
    Related,
    Evidence,
}

impl Relation {
    pub const ALL: [Relation; 4] = [Relation::Blocks, Relation::BlockedBy, Relation::Related, Relation::Evidence];

    pub fn title(self) -> &'static str {
        match self {
            Self::BlockedBy => "Blocked by",
            Self::Blocks => "Blocks",
            Self::Related => "Related to",
            Self::Evidence => "Evidence",
        }
    }

    /// The Add form's choice value.
    pub fn word(self) -> &'static str {
        match self {
            Self::BlockedBy => "blocked-by",
            Self::Blocks => "blocks",
            Self::Related => "relates",
            Self::Evidence => "evidence",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|relation| relation.word() == word)
    }

    /// What the Add form's field asks for.
    pub fn placeholder(self) -> &'static str {
        match self {
            Self::Evidence => "Web address or file path",
            _ => "Item id, like WEB-12",
        }
    }
}

/// One line of the Links section: the other item (by id) or the evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub relation: Relation,
    pub other: Option<String>,
    pub reference: Option<String>,
}

/// The links of item `this` as rows: blocked by, blocks, related, evidence; oldest first within each.
pub fn rows(links: &[Link], this: &str) -> Vec<Row> {
    let mut rows: Vec<(Relation, i64, Row)> = links
        .iter()
        .filter_map(|link| {
            let outgoing = link.source_item == this;
            let (relation, other) = match (link.kind, outgoing) {
                (LinkKind::Evidence, true) => (Relation::Evidence, None),
                (LinkKind::Evidence, false) => return None,
                (LinkKind::Blocks, true) => (Relation::Blocks, link.target_item.clone()),
                (LinkKind::Blocks, false) => (Relation::BlockedBy, Some(link.source_item.clone())),
                (LinkKind::Relates, true) => (Relation::Related, link.target_item.clone()),
                (LinkKind::Relates, false) => (Relation::Related, Some(link.source_item.clone())),
            };
            if !outgoing && link.target_item.as_deref() != Some(this) {
                return None;
            }
            let reference = (relation == Relation::Evidence).then(|| link.target_ref.clone().unwrap_or_default());
            Some((relation, link.created_at, Row { id: link.id.clone(), relation, other, reference }))
        })
        .collect();
    rows.sort_by_key(|(relation, at, _)| (*relation, *at));
    rows.into_iter().map(|(_, _, row)| row).collect()
}

/// The address to open for evidence: web and mail addresses only. A file path (or anything else)
/// is shown as text to copy.
pub fn href(reference: &str) -> Option<&str> {
    let reference = reference.trim();
    let lower = reference.to_ascii_lowercase();
    (["https://", "http://", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
        && !reference.chars().any(char::is_whitespace))
    .then_some(reference)
}

/// An item id as typed (`web-12 `) the way the board shows it (`WEB-12`), or `None` when it
/// doesn't look like one.
pub fn item_id(typed: &str) -> Option<String> {
    let typed = typed.trim().to_uppercase();
    let (key, number) = typed.rsplit_once('-')?;
    (!key.is_empty() && !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())).then_some(typed)
}

/// The `create_item_link` arguments for adding `relation` from item `this` to `other` (an item's
/// internal id) or to a reference. "Blocked by" is the other item's `blocks` link.
pub fn arguments(relation: Relation, this: &str, other: &str) -> Value {
    match relation {
        Relation::Blocks => json!({ "source_item": this, "kind": "blocks", "target_item": other }),
        Relation::BlockedBy => json!({ "source_item": other, "kind": "blocks", "target_item": this }),
        Relation::Related => json!({ "source_item": this, "kind": "relates", "target_item": other }),
        Relation::Evidence => json!({ "source_item": this, "kind": "evidence", "target_ref": other.trim() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: &str, source: &str, kind: LinkKind, target: Option<&str>, reference: Option<&str>, at: i64) -> Link {
        Link {
            id: id.into(),
            source_item: source.into(),
            kind,
            target_item: target.map(Into::into),
            target_ref: reference.map(Into::into),
            created_at: at,
        }
    }

    #[test]
    fn should_read_each_link_from_this_items_side() {
        let links = [
            link("1", "a", LinkKind::Relates, Some("c"), None, 1),
            link("2", "a", LinkKind::Evidence, None, Some("https://example.com/x"), 2),
            link("3", "b", LinkKind::Blocks, Some("a"), None, 3),
            link("4", "a", LinkKind::Blocks, Some("d"), None, 4),
            link("5", "e", LinkKind::Relates, Some("a"), None, 5),
        ];

        let rows = rows(&links, "a");

        let read: Vec<(Relation, Option<&str>)> = rows.iter().map(|row| (row.relation, row.other.as_deref())).collect();
        assert_eq!(
            read,
            [
                (Relation::BlockedBy, Some("b")),
                (Relation::Blocks, Some("d")),
                (Relation::Related, Some("c")),
                (Relation::Related, Some("e")),
                (Relation::Evidence, None),
            ]
        );
        assert_eq!(rows[4].reference.as_deref(), Some("https://example.com/x"));
    }

    #[test]
    fn should_open_only_web_and_mail_evidence() {
        assert_eq!(href(" https://tickets.example.com/7 "), Some("https://tickets.example.com/7"));
        assert_eq!(href("mailto:help@example.com"), Some("mailto:help@example.com"));
        assert_eq!(href("javascript:alert(1)"), None);
        assert_eq!(href(r"\\files\it\change-42.pdf"), None);
        assert_eq!(href("https://example.com/a b"), None);
    }

    #[test]
    fn should_read_typed_item_ids() {
        assert_eq!(item_id(" web-12 ").as_deref(), Some("WEB-12"));
        assert_eq!(item_id("HELP"), None);
        assert_eq!(item_id("HELP-x"), None);
    }

    #[test]
    fn should_make_blocked_by_the_other_items_blocks_link() {
        assert_eq!(
            arguments(Relation::BlockedBy, "a", "b"),
            json!({ "source_item": "b", "kind": "blocks", "target_item": "a" })
        );
        assert_eq!(Relation::from_word("blocked-by"), Some(Relation::BlockedBy));
    }
}
