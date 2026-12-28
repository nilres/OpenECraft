use super::*;

#[tokio::test]
async fn one_at_a_time_per_project_in_any_letter_case_and_others_beside_it() {
    let locks = ProjectLocks::default();
    let held = locks.lock("Plant").await;
    assert!(tokio::time::timeout(Duration::from_millis(20), locks.lock("plant")).await.is_err());
    let other = locks.lock("Other").await;
    assert_eq!(locks.finish(Duration::from_millis(20)).await, ["other", "plant"]);
    drop(held);
    drop(locks.lock("PLANT").await);
    drop(other);
    assert!(locks.finish(Duration::ZERO).await.is_empty());
}

#[tokio::test]
async fn names_nobody_uses_are_not_kept() {
    let locks = ProjectLocks::default();
    let held = locks.lock("Plant").await;
    for i in 0..1000 {
        drop(locks.lock(&format!("made up {i}")).await);
    }
    assert!(locks.count() <= 2, "{}", locks.count());
    assert!(tokio::time::timeout(Duration::from_millis(20), locks.lock("Plant")).await.is_err(), "one in use stays");
    drop(held);
}
