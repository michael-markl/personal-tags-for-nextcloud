// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn set(tags: &[&str]) -> TagSet {
    tags.iter().map(|tag| tag.to_string()).collect()
}

/// Like the Linux attribute: commas and surrounding spaces cannot be stored.
fn storable(tag: &str) -> bool {
    !tag.contains(',') && tag == tag.trim()
}

fn run(base: Option<&[&str]>, local: &[&str], remote: &[&str]) -> Plan {
    run_replaced(base, local, remote, false)
}

fn run_replaced(base: Option<&[&str]>, local: &[&str], remote: &[&str], replaced: bool) -> Plan {
    let base = base.map(set);
    let (local, remote) = (set(local), set(remote));
    plan(
        &Input {
            base: base.as_ref(),
            local: &local,
            remote: &remote,
            replaced,
        },
        &storable,
    )
}

#[test]
fn unchanged_tags_need_nothing() {
    let plan = run(Some(&["a"]), &["a"], &["a"]);
    assert_eq!(
        plan,
        Plan {
            result: set(&["a"]),
            base_used: true,
            ..Plan::default()
        }
    );
}

#[test]
fn local_addition_goes_to_the_server() {
    let plan = run(Some(&[]), &["new"], &[]);
    assert_eq!(plan.remote_add, set(&["new"]));
    assert_eq!(plan.new_local, None);
}

#[test]
fn remote_addition_goes_to_the_local_file() {
    let plan = run(Some(&[]), &[], &["new"]);
    assert_eq!(plan.new_local, Some(set(&["new"])));
    assert!(!plan.changes_remote());
}

#[test]
fn local_removal_goes_to_the_server() {
    let plan = run(Some(&["a", "b"]), &["a"], &["a", "b"]);
    assert_eq!(plan.remote_remove, set(&["b"]));
    assert_eq!(plan.result, set(&["a"]));
}

#[test]
fn remote_removal_goes_to_the_local_file() {
    let plan = run(Some(&["a", "b"]), &["a", "b"], &["a"]);
    assert_eq!(plan.new_local, Some(set(&["a"])));
    assert!(!plan.changes_remote());
}

#[test]
fn removal_on_both_sides_needs_nothing() {
    let plan = run(Some(&["a"]), &[], &[]);
    assert_eq!(
        plan,
        Plan {
            base_used: true,
            ..Plan::default()
        }
    );
}

#[test]
fn concurrent_changes_are_merged() {
    let plan = run(
        Some(&["keep", "ldrop", "rdrop"]),
        &["keep", "ladd", "rdrop"],
        &["keep", "ldrop", "radd"],
    );
    assert_eq!(plan.result, set(&["keep", "ladd", "radd"]));
    assert_eq!(plan.remote_add, set(&["ladd"]));
    assert_eq!(plan.remote_remove, set(&["ldrop"]));
    assert_eq!(plan.new_local, Some(set(&["keep", "ladd", "radd"])));
}

#[test]
fn unknown_base_only_adds() {
    let plan = run(None, &["local"], &["remote"]);
    assert_eq!(plan.result, set(&["local", "remote"]));
    assert_eq!(plan.remote_add, set(&["local"]));
    assert_eq!(plan.new_local, Some(set(&["local", "remote"])));
}

#[test]
fn case_variants_are_different_tags() {
    let plan = run(Some(&["Work"]), &["Work", "work"], &["Work"]);
    assert_eq!(plan.remote_add, set(&["work"]));
}

#[test]
fn unstorable_remote_tags_are_kept_and_not_written_locally() {
    let plan = run(Some(&[" padded ", "a,b"]), &[], &[" padded ", "a,b"]);
    assert!(!plan.changes_remote());
    assert_eq!(plan.new_local, None);

    let plan = run(None, &["x"], &["a,b"]);
    assert_eq!(plan.result, set(&["a,b", "x"]));
    assert_eq!(plan.new_local, None);
    assert_eq!(plan.remote_add, set(&["x"]));
}

#[test]
fn local_tags_the_server_cannot_hold_stay_local() {
    let long = "a".repeat(300);
    let plan = run(Some(&[]), &[&long, "ok"], &["remote"]);
    assert_eq!(plan.remote_add, set(&["ok"]));
    assert!(plan.new_local.as_ref().unwrap().contains(&long));
}

#[test]
fn replaced_file_restores_missing_tags_instead_of_removing_them() {
    let plan = run_replaced(Some(&["a", "b"]), &[], &["a", "b"], true);
    assert!(!plan.base_used);
    assert!(!plan.changes_remote());
    assert_eq!(plan.new_local, Some(set(&["a", "b"])));
}

#[test]
fn replaced_file_with_partly_lost_tags_restores_them() {
    let plan = run_replaced(Some(&["a", "b"]), &["a"], &["a", "b"], true);
    assert!(!plan.changes_remote());
    assert_eq!(plan.new_local, Some(set(&["a", "b"])));
}

#[test]
fn replaced_file_that_kept_its_tags_follows_normal_rules() {
    let plan = run_replaced(Some(&["a", "b"]), &["a", "b"], &["a"], true);
    assert_eq!(plan.new_local, Some(set(&["a"])));
}

#[test]
fn needs_reconcile_compares_known_sides_only() {
    let base = set(&["a"]);
    assert!(!needs_reconcile(Some(&base), Some(&set(&["a"])), None, &storable));
    assert!(needs_reconcile(Some(&base), Some(&set(&[])), None, &storable));
    assert!(needs_reconcile(Some(&base), None, Some(&set(&["a", "b"])), &storable));
    assert!(!needs_reconcile(Some(&base), None, None, &storable));
    assert!(!needs_reconcile(None, Some(&set(&[])), Some(&set(&[])), &storable));
    assert!(needs_reconcile(None, Some(&set(&["x"])), None, &storable));
    // An unstorable tag of the base is not missing locally.
    let base = set(&["a,b"]);
    assert!(!needs_reconcile(
        Some(&base),
        Some(&set(&[])),
        Some(&set(&["a,b"])),
        &storable
    ));
}

#[test]
fn updated_base_records_only_what_happened() {
    // The upload of "new" failed: the server still lacks it, so it is not agreed yet.
    assert_eq!(
        updated_base(Some(&set(&["a"])), &set(&["a", "new"]), &set(&["a"]), &storable),
        set(&["a"])
    );
    // A removal on one side only stays in the base for the next run.
    assert_eq!(
        updated_base(Some(&set(&["a", "b"])), &set(&["a"]), &set(&["a", "b"]), &storable),
        set(&["a", "b"])
    );
    assert_eq!(
        updated_base(None, &set(&["a", "x"]), &set(&["a", "y"]), &storable),
        set(&["a"])
    );
    assert_eq!(updated_base(None, &set(&[]), &set(&["a,b"]), &storable), set(&["a,b"]));
}

/// All subsets of `items`.
fn subsets(items: &[&str]) -> Vec<TagSet> {
    (0..1u32 << items.len())
        .map(|mask| {
            items
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, tag)| tag.to_string())
                .collect()
        })
        .collect()
}

#[test]
fn invariants_hold_for_all_combinations() {
    let remote_universe = ["a", "b", "a,b"];
    let local_universe = ["a", "b", "bad\nname"];
    let mut bases: Vec<Option<TagSet>> = vec![None];
    bases.extend(subsets(&remote_universe).into_iter().map(Some));
    let mut checked = 0;

    for base in &bases {
        for local in subsets(&local_universe) {
            for remote in subsets(&remote_universe) {
                for replaced in [false, true] {
                    let input = Input {
                        base: base.as_ref(),
                        local: &local,
                        remote: &remote,
                        replaced,
                    };
                    let plan = plan(&input, &storable);
                    let context = format!("base={base:?} local={local:?} remote={remote:?} replaced={replaced}");
                    let local_manageable: TagSet = local.iter().filter(|tag| is_manageable(tag)).cloned().collect();

                    // No tag is invented, and a tag on both sides is never dropped.
                    let union: TagSet = local_manageable.union(&remote).cloned().collect();
                    assert!(plan.result.is_subset(&union), "{context}");
                    assert!(
                        local_manageable
                            .intersection(&remote)
                            .all(|tag| plan.result.contains(tag)),
                        "{context}"
                    );
                    // An unknown base only adds.
                    if base.is_none() {
                        assert_eq!(plan.result, union, "{context}");
                    }
                    // Unstorable server tags are never removed because the local side lacks them.
                    assert!(
                        remote
                            .iter()
                            .filter(|tag| !storable(tag))
                            .all(|tag| plan.result.contains(tag)),
                        "{context}"
                    );
                    // A replaced file never causes removals on the server.
                    if replaced {
                        assert!(plan.remote_remove.is_empty(), "{context}");
                    }
                    // A removal needs the base to have had the tag.
                    let removed_anywhere = plan.remote_remove.iter().chain(local.iter().filter(|tag| {
                        plan.new_local
                            .as_ref()
                            .is_some_and(|new_local| !new_local.contains(*tag))
                    }));
                    for tag in removed_anywhere {
                        assert!(
                            base.as_ref().is_some_and(|base| base.contains(tag)),
                            "{context} removed {tag}"
                        );
                    }
                    let local_after = plan.new_local.clone().unwrap_or_else(|| local.clone());
                    // Unmanageable local tags survive, unstorable tags are never written.
                    assert!(
                        local
                            .iter()
                            .filter(|tag| !is_manageable(tag))
                            .all(|tag| local_after.contains(tag)),
                        "{context}"
                    );
                    assert!(
                        local_after
                            .iter()
                            .filter(|tag| is_manageable(tag))
                            .all(|tag| storable(tag)),
                        "{context}"
                    );

                    // Applying the plan and saving the base leaves nothing for the next run.
                    let mut remote_after = remote.clone();
                    remote_after.extend(plan.remote_add.iter().cloned());
                    remote_after.retain(|tag| !plan.remote_remove.contains(tag));
                    let new_base = updated_base(
                        if plan.base_used { base.as_ref() } else { None },
                        &local_after,
                        &remote_after,
                        &storable,
                    );
                    let again = super::plan(
                        &Input {
                            base: Some(&new_base),
                            local: &local_after,
                            remote: &remote_after,
                            replaced: false,
                        },
                        &storable,
                    );
                    assert_eq!(again.new_local, None, "{context}");
                    assert!(!again.changes_remote(), "{context}");
                    assert!(
                        !needs_reconcile(Some(&new_base), Some(&local_after), Some(&remote_after), &storable),
                        "{context}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 9 * 8 * 8 * 2);
}
