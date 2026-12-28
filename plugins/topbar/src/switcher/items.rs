//! topbar: pure Alt+Tab item construction and snap-group gating.

use super::*;
use crate::thumbs::PreviewCard;

const ADVANCED: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const TASKBAR_SNAPPED: &str = "TaskbarSnappedWindows";

/// Windows treats a missing or non-zero `TaskbarSnappedWindows` as enabled; `0` disables it.
pub(super) fn snap_groups_enabled(val: Option<u32>) -> bool {
    val != Some(0)
}

pub(super) fn snap_groups_setting() -> bool {
    snap_groups_enabled(i18n::reg::get_dword(ADVANCED, TASKBAR_SNAPPED))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Item<W, R> {
    Window(W),
    Group {
        members: Vec<(W, R)>,
        work: R,
        focus: W,
    },
}

/// Builds the ordered Alt+Tab card list from z-ordered windows `wins` and detected snap groups.
///
/// When `enabled` is false or a group has fewer than two members, only individual windows are
/// emitted in z-order. For each eligible group, the group card is placed immediately before its
/// most recently active member — except when that member is the current foreground window
/// (`wins[0]`), in which case the group card is appended at the end so one Alt+Tab still moves
/// to the previous window or group instead of re-selecting the active group.
pub(super) fn build_items<W: Copy + PartialEq, R: Copy>(
    wins: &[W],
    groups: &[(Vec<(W, R)>, R)],
    enabled: bool,
) -> Vec<Item<W, R>> {
    let mut items: Vec<Item<W, R>> = wins.iter().copied().map(Item::Window).collect();
    if !enabled || wins.is_empty() || groups.is_empty() {
        return items;
    }
    let foreground = wins[0];
    let mut trailing: Vec<Item<W, R>> = Vec::new();
    let mut seen_groups: Vec<Vec<W>> = Vec::new();
    for (members, work) in groups {
        if members.len() < 2 {
            continue;
        }
        let member_ids: Vec<W> = members.iter().map(|&(w, _)| w).collect();
        if seen_groups.iter().any(|s| s.len() == member_ids.len() && member_ids.iter().all(|w| s.contains(w))) {
            continue;
        }
        let Some(focus) = wins.iter().copied().find(|w| member_ids.contains(w)) else {
            continue;
        };
        seen_groups.push(member_ids);
        let card = Item::Group {
            members: members.clone(),
            work: *work,
            focus,
        };
        if focus == foreground {
            trailing.push(card);
        } else if let Some(pos) = items.iter().position(|it| matches!(it, Item::Window(w) if *w == focus)) {
            items.insert(pos, card);
        } else {
            trailing.push(card);
        }
    }
    items.extend(trailing);
    items
}

pub(super) fn build_preview_cards(wins: &[HWND], groups: &[snap_group::SnapGroup], enabled: bool) -> Vec<PreviewCard> {
    let raw: Vec<(Vec<(HWND, RECT)>, RECT)> = groups
        .iter()
        .map(|g| (g.members.iter().map(|m| (m.hwnd, m.rect)).collect(), g.work))
        .collect();
    build_items(wins, &raw, enabled)
        .into_iter()
        .map(|it| match it {
            Item::Window(w) => PreviewCard::Window(w),
            Item::Group { members, work, focus } => PreviewCard::Group { members, work, focus },
        })
        .collect()
}

pub(super) fn card_close_id(card: &PreviewCard) -> Option<HWND> {
    match card {
        PreviewCard::Window(w) => Some(*w),
        PreviewCard::Group { members, focus, .. } => Some(*focus).filter(|w| !w.is_null()).or_else(|| members.first().map(|&(w, _)| w)),
    }
}

pub(super) unsafe fn close_card(card: &PreviewCard) {
    match card {
        PreviewCard::Window(w) => { PostMessageW(*w, WM_CLOSE, 0, 0); }
        PreviewCard::Group { members, .. } => {
            for &(w, _) in members { PostMessageW(w, WM_CLOSE, 0, 0); }
        }
    }
}

pub(super) unsafe fn activate_card(card: PreviewCard, cancel: bool) {
    match card {
        PreviewCard::Window(w) => {
            if !cancel && w as isize != FS_WND.get() { FS_LEFT.set(now_ms()); }
            switch_to_card(w);
        }
        PreviewCard::Group { members, focus, .. } => {
            let live: Vec<HWND> = members.iter().map(|&(w, _)| w).filter(|&w| IsWindowVisible(w) != 0).collect();
            let last = live.iter().copied().find(|&w| w == focus).or_else(|| live.first().copied());
            if let Some(t) = last {
                if !cancel && t as isize != FS_WND.get() { FS_LEFT.set(now_ms()); }
                bring_group(&live, Some(t));
            }
        }
    }
}

/// Removes a destroyed or hidden window from the open switcher cards, dropping any group that
/// falls below two members and adjusting `sel` in place. Returns `Some(is_empty)` when at least
/// one card changed.
pub(super) fn remove_window_from_cards(cards: &mut Vec<PreviewCard>, sel: &mut usize, w: HWND) -> Option<bool> {
    let mut changed = false;
    let mut i = 0;
    while i < cards.len() {
        let drop_card = match &mut cards[i] {
            PreviewCard::Window(hw) => *hw == w,
            PreviewCard::Group { members, focus, .. } => {
                let before = members.len();
                members.retain(|&(mw, _)| mw != w);
                if members.len() != before {
                    changed = true;
                    if !members.is_empty() && !members.iter().any(|&(mw, _)| mw == *focus) {
                        *focus = members[0].0;
                    }
                }
                members.len() < 2
            }
        };
        if drop_card {
            cards.remove(i);
            changed = true;
            if i < *sel {
                *sel = sel.saturating_sub(1);
            }
        } else {
            i += 1;
        }
    }
    if !changed {
        return None;
    }
    *sel = (*sel).min(cards.len().saturating_sub(1));
    Some(cards.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_snapped_windows_setting_treats_missing_and_nonzero_as_enabled() {
        assert!(snap_groups_enabled(None));
        assert!(snap_groups_enabled(Some(1)));
        assert!(snap_groups_enabled(Some(2)));
        assert!(!snap_groups_enabled(Some(0)));
    }

    #[test]
    fn disabled_setting_emits_only_individual_windows_in_order() {
        let wins = [10u32, 20, 30];
        let groups = [(vec![(20, [0, 0, 10, 10]), (30, [10, 0, 20, 10])], [0, 0, 20, 10])];
        let items = build_items(&wins, &groups, false);
        assert_eq!(items, vec![Item::Window(10), Item::Window(20), Item::Window(30)]);
    }

    #[test]
    fn background_group_is_inserted_before_its_mru_member() {
        let wins = [10u32, 20, 30];
        let work = [0, 0, 1920, 1032];
        let members = vec![(20, [0, 0, 960, 1032]), (30, [960, 0, 1920, 1032])];
        let items = build_items(&wins, &[(members.clone(), work)], true);
        assert_eq!(
            items,
            vec![
                Item::Window(10),
                Item::Group { members, work, focus: 20 },
                Item::Window(20),
                Item::Window(30),
            ]
        );
    }

    #[test]
    fn foreground_group_is_appended_so_alt_tab_still_moves_past_active() {
        let wins = [20u32, 30, 10];
        let work = [0, 0, 1920, 1032];
        let members = vec![(20, [0, 0, 960, 1032]), (30, [960, 0, 1920, 1032])];
        let items = build_items(&wins, &[(members.clone(), work)], true);
        assert_eq!(
            items,
            vec![
                Item::Window(20),
                Item::Window(30),
                Item::Window(10),
                Item::Group { members, work, focus: 20 },
            ]
        );
    }

    #[test]
    fn ignores_single_member_groups_and_deduplicates_duplicates() {
        let wins = [1u32, 2, 3];
        let work = [0, 0, 100, 100];
        let lone = (vec![(2, [0, 0, 50, 100])], work);
        let g1 = (vec![(2, [0, 0, 50, 100]), (3, [50, 0, 100, 100])], work);
        let g2 = (vec![(3, [50, 0, 100, 100]), (2, [0, 0, 50, 100])], work);
        let items = build_items(&wins, &[lone, g1.clone(), g2], true);
        assert_eq!(
            items,
            vec![
                Item::Window(1),
                Item::Group { members: g1.0, work, focus: 2 },
                Item::Window(2),
                Item::Window(3),
            ]
        );
    }

    #[test]
    fn multiple_groups_keep_individual_order_and_empty_wins_stays_empty() {
        let work = [0, 0, 100, 100];
        let fg_group = (vec![(1, work), (2, work)], work);
        let bg_group = (vec![(3, work), (4, work)], work);
        let items = build_items(&[1u32, 2, 3, 4], &[fg_group.clone(), bg_group.clone()], true);
        assert_eq!(
            items,
            vec![
                Item::Window(1),
                Item::Window(2),
                Item::Group { members: bg_group.0, work, focus: 3 },
                Item::Window(3),
                Item::Window(4),
                Item::Group { members: fg_group.0.clone(), work, focus: 1 },
            ]
        );
        assert!(build_items::<u32, [i32; 4]>(&[], &[fg_group], true).is_empty());
    }

    #[test]
    fn remove_window_drops_groups_below_two_and_adjusts_selection() {
        let w1 = 0x101usize as HWND;
        let w2 = 0x102usize as HWND;
        let w3 = 0x103usize as HWND;
        let r = RECT { left: 0, top: 0, right: 100, bottom: 100 };
        let mut cards = vec![
            PreviewCard::Group { members: vec![(w1, r), (w2, r), (w3, r)], work: r, focus: w1 },
            PreviewCard::Window(w1),
            PreviewCard::Window(w2),
        ];
        let mut sel = 2;
        assert_eq!(remove_window_from_cards(&mut cards, &mut sel, w1), Some(false));
        assert_eq!(cards.len(), 2);
        assert_eq!(sel, 1);
        match &cards[0] {
            PreviewCard::Group { members, focus, .. } => {
                assert_eq!(members.len(), 2);
                assert_eq!(*focus, w2);
            }
            PreviewCard::Window(_) => panic!("group with 2 remaining members must stay"),
        }
        assert_eq!(remove_window_from_cards(&mut cards, &mut sel, w2), Some(true));
        assert!(cards.is_empty());
        assert_eq!(sel, 0);
    }
}
