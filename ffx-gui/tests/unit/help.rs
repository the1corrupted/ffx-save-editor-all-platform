//! Tests of `ffx-gui/src/help.rs`.

use super::*;

/// The titles of the topics in the English help.
pub fn titles() -> impl Iterator<Item = &'static str> {
    split_topics(ENGLISH).map(|(title, _)| title)
}

#[test]
fn every_tab_has_a_topic() {
    let titles: Vec<_> = topics().map(|(t, _)| t).collect();
    for tab in crate::Tab::ALL {
        assert!(titles.contains(&tab.name()), "no help for {}", tab.name());
    }
    assert_eq!(titles[0], FILES);
    assert!(topics().all(|(_, text)| !text.is_empty()));
}

#[test]
fn sub_headings_stay_in_their_topic() {
    let t: Vec<_> = split_topics("# A\n\n## Part\n\ntext\n\n# B\n\n- b\n").collect();
    assert_eq!(t, [("A", "## Part\n\ntext"), ("B", "- b")]);
}

#[test]
fn bullets_keep_what_belongs_to_them() {
    let b = |bullet, md: &str| Block { bullet, md: md.into() };
    let md = "Intro\n\n- one\n  more\n  - nested\n- two\n\n## Part\n\n1. first\n2. second\n\n```\n- code\n```\n";
    assert_eq!(blocks(md), [b(false, "Intro"), b(true, "one\nmore\n- nested"), b(true, "two"), b(false, "## Part\n\n1. first\n2. second\n\n```\n- code\n```")]);
}
