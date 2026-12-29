use super::*;
use crate::testing::table;

#[test]
fn deleted_records_are_left_out_with_and_without_bytes_behind_the_mark() {
    let rows = [(vec![1; 12], false), (vec![2; 12], true), (vec![3; 12], false)];
    for tail in [false, true] {
        let (index, data) = table(12, &rows, tail);
        let read = Table::read(&index, &data).unwrap();
        assert_eq!(read.records().map(|r| (r.len(), r[0])).collect::<Vec<_>>(), [(12, 1), (12, 3)]);
    }
}

#[test]
fn an_empty_table_has_no_records_and_files_that_do_not_belong_together_are_refused() {
    let (index, data) = table(12, &[], true);
    assert_eq!(Table::read(&index, &data).unwrap().records().count(), 0);
    assert!(Table::read(&index, &[0; 34]).is_none(), "more data than the index says");
    assert!(Table::read(&[], &data).is_none() && Table::read(b"no index file at all, but long enough", &data).is_none());
}
