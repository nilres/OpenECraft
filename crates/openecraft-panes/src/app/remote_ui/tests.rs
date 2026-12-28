use super::*;
use std::cell::Cell;

#[test]
fn answers_are_asked_once_until_the_project_or_the_sections_change() {
    let mut session = Session::new(Project::default(), None);
    let asked = Cell::new(0);
    let mut answers = Answers::default();
    let mut frame = |session: &Session, sections: &[Arc<ReadOnly>]| {
        for key in ["-A1", "-A2"] {
            let why = answers.kept(session, sections, key, |_| {
                asked.set(asked.get() + 1);
                None
            });
            assert_eq!(why, None);
        }
        asked.get()
    };
    assert_eq!(frame(&session, &[]), 0, "nothing without sections");
    let sections = vec![Arc::new(ReadOnly::default())];
    assert_eq!((frame(&session, &sections), frame(&session, &sections)), (2, 2));
    edit_copy(&mut session, "edit", |prj| {
        prj.info.name = "Changed".into();
        Ok(())
    })
    .unwrap();
    assert_eq!((frame(&session, &sections), frame(&session, &sections)), (4, 4));
    let others = vec![Arc::new(ReadOnly::default())];
    assert_eq!((frame(&session, &others), frame(&session, &others)), (6, 6));
}
