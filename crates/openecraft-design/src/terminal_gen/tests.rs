use super::*;

fn blocks(designations: &str, count: u32, single: bool) -> Result<Vec<Vec<String>>, String> {
    Pattern::read(designations, count, single)?.blocks()
}

#[test]
fn the_first_number_of_every_designation_counts_up() {
    assert_eq!(blocks("1; 1+,1- 1PE", 2, false).unwrap(), [["1", "1+", "1-", "1PE"], ["2", "2+", "2-", "2PE"]]);
    assert_eq!(blocks("A08.1", 3, false).unwrap(), [["A08.1"], ["A09.1"], ["A10.1"]]);
    // Nothing to count up for one terminal alone.
    assert_eq!(blocks("PE", 1, false).unwrap(), [["PE"]]);
}

#[test]
fn a_pattern_that_gives_no_terminals_is_refused() {
    for (designations, count) in [("", 1), (" , ", 1), ("1", 0), ("1", MAX_SPARES + 1), ("1, 2", MAX_SPARES), ("PE", 2), ("1@2", 1), ("4294967295", 2), ("99999999999", 2)] {
        assert!(blocks(designations, count, false).is_err(), "{designations} {count}");
    }
    let ten = "1,2,3,4,5,6,7,8,9,10";
    assert!(blocks(ten, 1, false).is_err() && blocks(ten, 1, true).is_ok());
}

#[test]
fn a_designation_is_never_there_twice() {
    let mut prj = Project::default();
    generate(&mut prj, "-X1", &Pattern::read("1, 2", 1, true).unwrap()).unwrap();
    let before = prj.clone();
    for (designations, count) in [("2", 1), ("3, 3", 1), ("3, 4", 2)] {
        assert!(generate(&mut prj, "-X1", &Pattern::read(designations, count, true).unwrap()).unwrap_err().contains("twice"), "{designations}");
    }
    assert!(generate(&mut prj, "X 2", &Pattern::read("1", 1, false).unwrap()).is_err());
    assert_eq!(prj, before);
}

/// Sorted by designation PE1 and PE2 would stand after all numbers, away from their blocks.
#[test]
fn the_levels_of_a_block_stay_together() {
    let mut prj = Project::default();
    generate(&mut prj, "-X1", &Pattern::read("1, PE1", 2, false).unwrap()).unwrap();
    let labels: Vec<String> = strips::all_terminals(&prj, "-X1").into_iter().map(|t| t.key).collect();
    assert_eq!(labels, ["1", "PE1", "2", "PE2"]);
    let two_levels = |m: &String| m.contains("levels");
    assert!(strips::level_problems(&prj, "-X1").iter().all(two_levels), "{:?}", strips::level_problems(&prj, "-X1"));
}

/// The one-line form with a range, and the same with a count.
#[test]
fn a_range_says_how_many_terminals() {
    assert_eq!(blocks("1,1+,1-,1PE,2-5PE", 1, false), blocks("1,1+,1-,1PE", 5, false));
    assert_eq!(blocks("1a,1b,2a-8b", 1, true), blocks("1a,1b", 8, true));
    assert_eq!(blocks("7-10", 1, false), blocks("7", 4, false));
    assert!(blocks("1-10", 2, false).is_err());
    // No range that goes on from the first terminal: designations as they are.
    assert_eq!(blocks("1, 3-5", 1, true).unwrap(), [["1", "3-5"]]);
    assert_eq!(blocks("1-", 1, true).unwrap(), [["1-"]]);
    assert_eq!(blocks("10-7", 1, true).unwrap(), [["10-7"]]);
}
