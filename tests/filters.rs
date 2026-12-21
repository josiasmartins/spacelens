//! End-to-end: search box, size filter and the "unused for N years" slider.
mod common;
use common::*;

#[test]
fn e2e_search_matches_names_and_folders_ignoring_case() {
    if skip() {
        return;
    }
    let (_f, out) = run(
        "filters-search",
        "wait:scan,view:largest,search:report,search:REPORT,search:archive,search:ação,search:nested,search:zzz-none,search:",
    );
    let rows: Vec<u64> = out.steps.iter().skip(2).map(|s| s.num("rows")).collect();
    assert_eq!(rows, [2, 2, 1, 1, 1, 0, FILES as u64], "report, REPORT, archive (folder), ação, nested (folder), none, cleared");
}

#[test]
fn e2e_search_results_keep_the_size_order() {
    if skip() {
        return;
    }
    let (_f, out) = run("filters-order", "wait:scan,view:largest,search:report");
    assert!(["report.pdf", "report_backup.pdf"].contains(&out.last().get("first")));
}

#[test]
fn e2e_minimum_size_filter() {
    if skip() {
        return;
    }
    let (_f, out) = run("filters-size", "wait:scan,view:largest,size:1,size:2,size:3,size:4,size:0");
    let rows: Vec<u64> = out.steps.iter().skip(2).map(|s| s.num("rows")).collect();
    // >=1 MB: movie x2, song x2, old.zip ; >=10 MB / 100 MB / 1 GB: none ; any size: all
    assert_eq!(rows, [5, 0, 0, 0, FILES as u64]);
}

#[test]
fn e2e_search_and_size_filter_combine() {
    if skip() {
        return;
    }
    let (_f, out) = run("filters-combo", "wait:scan,view:largest,size:1,search:song,search:movie,search:report");
    let rows: Vec<u64> = out.steps.iter().skip(3).map(|s| s.num("rows")).collect();
    assert_eq!(rows, [2, 2, 0], "the reports are smaller than 1 MB");
}

#[test]
fn e2e_old_files_follow_the_years_slider() {
    if skip() {
        return;
    }
    let (_f, out) = run("filters-years", "wait:scan,view:old,years:1,years:6,years:9,years:10,years:2");
    let rows: Vec<u64> = out.steps.iter().skip(2).map(|s| s.num("rows")).collect();
    assert_eq!(rows, [2, 1, 0, 0, 2], "1 y: both; 6 y: only the 8-year-old file; 9 and 10 y: none; 2 y: both");
}

#[test]
fn e2e_old_files_can_also_be_searched_and_size_filtered() {
    if skip() {
        return;
    }
    let (_f, out) = run("filters-old-combo", "wait:scan,view:old,search:zip,search:,size:1,size:0");
    let rows: Vec<u64> = out.steps.iter().skip(2).map(|s| s.num("rows")).collect();
    assert_eq!(rows, [1, 2, 1, 2]);
}

#[test]
fn e2e_filters_are_kept_when_changing_screens() {
    if skip() {
        return;
    }
    let (_f, out) = run("filters-keep", "wait:scan,view:largest,search:report,view:old,view:largest");
    assert_eq!(out.last().num("rows"), 2, "the search text is still there");
}

#[test]
fn e2e_unicode_search() {
    if skip() {
        return;
    }
    let (_f, out) = run("filters-unicode", "wait:scan,view:largest,search:AÇÃO,search:ação");
    assert_eq!(out.steps[2].num("rows"), 1, "upper case non-ASCII letters match too");
    assert_eq!(out.last().num("rows"), 1);
}
