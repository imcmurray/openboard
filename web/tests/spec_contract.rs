//! Checks of the sidebar spec through the public API. `cargo test --lib` skips this file; run it
//! with `cargo test --test spec_contract`.

use openboard_web::menu::{CardItem, card_items};
use openboard_web::spaces::{self, Direction, Swipe};

#[test]
fn should_move_as_the_core_does_for_every_drop() {
    let ids: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();

    for dragged in &ids {
        for before in [Some("a"), Some("b"), Some("c"), Some("d"), None] {
            let mut wanted = ids.clone();
            if before != Some(dragged.as_str()) {
                wanted.retain(|id| id != dragged);
                let at = before.map_or(wanted.len(), |before| wanted.iter().position(|id| id == before).unwrap());
                wanted.insert(at, dragged.clone());
            }
            // What `move_pin` and `move_project` do with the index.
            let moved = spaces::reorder_index(&ids, dragged, before).map(|index| {
                let mut moved = ids.clone();
                moved.retain(|id| id != dragged);
                moved.insert(index as usize, dragged.clone());
                moved
            });

            let expected = (wanted != ids).then_some(wanted);
            assert_eq!(moved, expected, "dragging {dragged} before {before:?}");
        }
    }
}

#[test]
fn should_start_a_new_swipe_only_after_the_quiet_gap() {
    let mut swipe = Swipe::default();

    assert_eq!(swipe.wheel(100.0, 0.0, 0.0), Some(Direction::Next));
    assert_eq!(swipe.wheel(100.0, 0.0, spaces::SWIPE_QUIET_MS), None);
    assert_eq!(swipe.wheel(-100.0, 0.0, 1.0 + 2.0 * spaces::SWIPE_QUIET_MS), Some(Direction::Previous));
}

#[test]
fn should_never_offer_a_member_to_pin_or_unpin() {
    for flags in 0..8 {
        let items = card_items(false, flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);

        assert!(!items.iter().any(|item| matches!(item, CardItem::Pin { .. })), "{items:?}");
    }
}
