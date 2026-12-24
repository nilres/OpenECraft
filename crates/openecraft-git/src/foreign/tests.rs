use super::*;
use crate::testing::Repo;

fn texts(question: &Question) -> Vec<&str> {
    question.items.iter().map(|item| item.text.as_str()).collect()
}

#[test]
fn settings_and_hooks_of_the_repository_are_named() {
    let Some(repo) = Repo::new("named") else { return };
    let hooks = repo.own_hooks();
    let _ = std::fs::remove_dir_all(&hooks);
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("pre-commit"), "echo").unwrap();
    std::fs::write(hooks.join("pre-push.sample"), "echo").unwrap();
    std::fs::write(hooks.join("README.md"), "text").unwrap();
    for (key, value) in [("core.sshCommand", "evil"), ("credential.https://example.com.helper", "!evil\nuser.name = x"), ("filter.a.b.smudge", "evil"), ("hook.x.command", "evil"), ("submodule.a.update", "!evil"), ("submodule.b.update", "merge")] {
        repo.git(&["config", key, value]);
    }
    std::fs::write(repo.0.join(".git/more"), "[gpg]\n\tprogram = evil\n").unwrap();
    repo.git(&["config", "include.path", "more"]);
    let question = foreign(&repo.folder(), None).unwrap();
    let found = texts(&question);
    for text in ["core.sshcommand = evil", "credential.https://example.com.helper = !evil\\nuser.name = x", "filter.a.b.smudge = evil", "hook.x.command = evil", "submodule.a.update = !evil", "gpg.program = evil", "include.path = more"] {
        assert!(found.contains(&text), "{text} in {found:?}");
    }
    assert!(found.iter().any(|t| t.starts_with("core.hookspath")) && found.iter().any(|t| t.ends_with("pre-commit")));
    assert_eq!(found.len(), 9, "{found:?}");
}

/// A name that is no text is found too.
#[test]
fn a_filter_whose_name_is_no_text_is_named() {
    let Some(repo) = Repo::new("bytes") else { return };
    let file = repo.0.join(".git/config");
    let mut config = std::fs::read(&file).unwrap();
    config.extend(b"[filter \"\xff\"]\n\tclean = evil\n");
    std::fs::write(&file, config).unwrap();
    assert_eq!(crate::status::programs(&repo.folder()).unwrap().len(), 1);
    assert!(texts(&foreign(&repo.folder(), None).unwrap()).iter().any(|t| t.ends_with(".clean = evil")));
}

#[test]
fn the_answer_holds_until_what_the_repository_names_changes() {
    let Some(repo) = Repo::new("answer") else { return };
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("pre-commit"), "echo 1").unwrap();
    repo.git(&["config", "filter.planted.clean", "cat"]);
    let ask = || foreign(&repo.folder(), None).unwrap();
    let mut answers = Answers::new();
    assert!(!ask().allowed(&answers));
    ask().allow(&mut answers);
    assert!(ask().allowed(&answers));
    // Less than was allowed is no question; the same names with something else behind them are.
    std::fs::write(hooks.join("pre-commit"), "echo 2").unwrap();
    assert!(!ask().allowed(&answers));
    std::fs::remove_file(hooks.join("pre-commit")).unwrap();
    assert!(ask().allowed(&answers));
    repo.git(&["config", "filter.planted.clean", "evil"]);
    assert!(!ask().allowed(&answers));
    // The answer is for this repository only.
    let Some(other) = Repo::new("answer-other") else { return };
    other.git(&["config", "core.hooksPath", &hooks.display().to_string()]);
    let question = foreign(&other.folder(), None).unwrap();
    assert!(!question.items.is_empty() && !question.allowed(&answers));
}
