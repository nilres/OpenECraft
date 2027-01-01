use super::*;
use crate::test_steps::texts_seen;

fn msg(level: Level, text: &str) -> Message {
    Message { text: text.into(), detail: String::new(), level }
}

#[test]
fn the_same_message_in_a_row_is_counted() {
    let mut log = SessionLog::default();
    for (now, level, text) in [(1000, Level::Error, "Failed"), (2000, Level::Error, "Failed"), (3000, Level::Ok, "Saved"), (4000, Level::Error, "Failed")] {
        log.add(now, &msg(level, text));
    }
    let seen: Vec<_> = log.entries().iter().map(|e| (e.first, e.last, e.count, e.text.as_str())).collect();
    assert_eq!(seen, [(1000, 2000, 2, "Failed"), (3000, 3000, 1, "Saved"), (4000, 4000, 1, "Failed")]);
    assert_eq!(log.unseen(), 3);
    // Another level or detail is another message.
    log.add(5000, &msg(Level::Warning, "Failed"));
    log.add(6000, &Message { detail: "why".into(), ..msg(Level::Warning, "Failed") });
    assert_eq!(log.entries().len(), 5);
}

#[test]
fn the_oldest_entries_go_first() {
    let mut log = SessionLog::default();
    for i in 0..MAX_ENTRIES as u64 + 5 {
        log.add(i, &msg(Level::Info, &i.to_string()));
    }
    assert_eq!((log.entries().len(), log.entries()[0].text.as_str()), (MAX_ENTRIES, "5"));
}

#[test]
fn the_log_is_exported_as_csv() {
    let mut log = SessionLog::default();
    log.add(0, &Message { detail: "line 1\nline 2".into(), ..msg(Level::Error, "Not saved; \"a\"") });
    log.add(1500, &msg(Level::Ok, "Saved"));
    let rows = openecraft_parts::parse_csv(&log.to_csv());
    assert_eq!(rows[0], ["First", "Last", "Count", "Level", "Message", "Detail"]);
    assert_eq!(rows[1], ["1970-01-01T00:00:00.000Z", "1970-01-01T00:00:00.000Z", "1", "error", "Not saved; \"a\"", "line 1\nline 2"]);
    assert_eq!(rows[2][1..5], ["1970-01-01T00:00:01.500Z", "1", "done", "Saved"]);
}

#[test]
fn the_pane_shows_the_chosen_levels_and_takes_the_mark_away() {
    let mut log = SessionLog::default();
    log.add(0, &msg(Level::Ok, "Saved"));
    log.add(0, &msg(Level::Warning, "Old part"));
    log.add(0, &msg(Level::Error, "Failed"));
    for (least, shown) in [(Least::All, vec!["Failed", "Old part", "Saved"]), (Least::Warnings, vec!["Failed", "Old part"]), (Least::Errors, vec!["Failed"])] {
        log.least = least;
        let texts = texts_seen(&egui::Context::default(), |ui| drop(session_log_pane(&mut log, ui)));
        let messages: Vec<&str> = texts.iter().map(String::as_str).filter(|t| ["Failed", "Old part", "Saved"].contains(t)).collect();
        assert_eq!(messages, shown, "{least:?}");
    }
    assert_eq!(log.unseen(), 0);
}
