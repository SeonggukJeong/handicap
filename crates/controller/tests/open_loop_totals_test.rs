use std::collections::HashSet;

use handicap_controller::store;
use handicap_controller::store::open_loop::{
    OpenLoopTotal, all_workers_counted, insert_open_loop_seconds, open_loop_seconds,
    open_loop_totals, open_loop_workers, sum_by_second,
};

fn t(ts_second: i64, launched: i64, completed: i64, dropped: i64) -> OpenLoopTotal {
    OpenLoopTotal {
        ts_second,
        launched,
        completed,
        dropped,
    }
}

async fn seeded() -> store::Db {
    let db = store::connect("sqlite::memory:").await.unwrap();
    insert_open_loop_seconds(&db, "A", "w0", &[(1000, 5, 4, 0), (1001, 6, 6, 1)])
        .await
        .unwrap();
    insert_open_loop_seconds(&db, "A", "w1", &[(1001, 3, 2, 0), (1002, 2, 3, 0)])
        .await
        .unwrap();
    insert_open_loop_seconds(&db, "B", "w0", &[(1001, 100, 100, 100)])
        .await
        .unwrap();
    db
}

#[tokio::test]
async fn totals_sum_workers_and_isolate_runs() {
    let db = seeded().await;
    let totals = open_loop_totals(&db, "A").await.unwrap();
    assert_eq!(
        totals,
        vec![t(1000, 5, 4, 0), t(1001, 9, 8, 1), t(1002, 2, 3, 0)]
    );
}

#[tokio::test]
async fn sum_by_second_matches_sql() {
    let db = seeded().await;
    let rows = open_loop_seconds(&db, "A").await.unwrap();
    assert_eq!(
        sum_by_second(&rows),
        open_loop_totals(&db, "A").await.unwrap()
    );
}

#[tokio::test]
async fn open_loop_workers_are_distinct_per_run() {
    let db = seeded().await;
    let mut workers = open_loop_workers(&db, "A").await.unwrap();
    workers.sort();
    assert_eq!(workers, ["w0", "w1"]);
    assert!(open_loop_workers(&db, "nope").await.unwrap().is_empty());
}

#[test]
fn all_workers_counted_requires_every_metric_worker() {
    let counted: HashSet<&str> = ["w0", "w1"].into_iter().collect();
    assert!(all_workers_counted(["w0", "w1"], &counted));
    assert!(all_workers_counted(["w0"], &counted));
    assert!(!all_workers_counted(["w0", "w2"], &counted));
    assert!(all_workers_counted([], &counted));
}

#[tokio::test]
async fn totals_empty_for_unknown_run() {
    let db = seeded().await;
    assert!(open_loop_totals(&db, "nope").await.unwrap().is_empty());
}
