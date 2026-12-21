//! End-to-end: selecting duplicate copies in the duplicates screen.
mod common;
use common::*;

#[test]
fn e2e_select_the_extra_copies_of_one_group() {
    if skip() {
        return;
    }
    let (_f, out) = run("dups-group", "wait:scan,wait:dupes,view:dupes,group:0");
    let s = out.last();
    assert_eq!((s.num("selected"), s.num("selected_bytes")), (1, 3_000_000), "the movie copy; the oldest is kept");
}

#[test]
fn e2e_select_every_extra_copy_at_once() {
    if skip() {
        return;
    }
    let (_f, out) = run("dups-extras", "wait:scan,wait:dupes,view:dupes,extras");
    let s = out.last();
    assert_eq!((s.num("selected"), s.num("selected_bytes")), (2, WASTED_100KB), "selected space equals wasted space");
}

#[test]
fn e2e_selecting_a_group_twice_does_not_select_twice() {
    if skip() {
        return;
    }
    let (_f, out) = run("dups-twice", "wait:scan,wait:dupes,view:dupes,group:0,group:0,extras");
    assert_eq!(out.last().num("selected"), 2);
}

#[test]
fn e2e_clear_selection() {
    if skip() {
        return;
    }
    let (_f, out) = run("dups-clear", "wait:scan,wait:dupes,view:dupes,extras,clear");
    assert_eq!((out.last().num("selected"), out.last().num("selected_bytes")), (0, 0));
}

#[test]
fn e2e_individual_copies_can_be_toggled() {
    if skip() {
        return;
    }
    // rows of the duplicates screen: movie, movie_copy, report, report_backup
    let (_f, out) = run("dups-toggle", "wait:scan,wait:dupes,view:dupes,select:1,select:3,select:3");
    let sel: Vec<u64> = out.steps.iter().skip(3).map(|s| s.num("selected")).collect();
    assert_eq!(sel, [1, 2, 1]);
    assert_eq!(out.last().num("selected_bytes"), 3_000_000);
}

#[test]
fn e2e_a_lower_minimum_includes_the_small_group_too() {
    if skip() {
        return;
    }
    let f = Fixture::standard("dups-small");
    let out = Gui::new(&f, "wait:scan,wait:dupes,view:dupes,extras").env("SPACELENS_DUP_MIN", "0").run();
    assert_eq!((out.last().num("selected"), out.last().num("selected_bytes")), (3, WASTED_1KB));
}

#[test]
fn e2e_selection_is_cleared_by_a_new_scan() {
    if skip() {
        return;
    }
    let (_f, out) = run("dups-newscan", "wait:scan,wait:dupes,view:dupes,extras,rescan,wait:scan");
    assert_eq!(out.last().num("selected"), 0);
}
