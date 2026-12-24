//! 부하기가 센 새 연결 수(초별)의 저장과 읽기.

use sqlx::Row;

use super::Db;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionSecondRow {
    pub worker_id: String,
    pub ts_second: i64,
    pub opened: i64,
}

/// `rows` = `(ts_second, opened)`. 한 트랜잭션, 같은 키는 keep-first.
pub async fn insert_connection_seconds(
    db: &Db,
    run_id: &str,
    worker_id: &str,
    rows: &[(i64, i64)],
) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    for &(ts_second, opened) in rows {
        sqlx::query(
            "INSERT INTO run_connection_seconds(run_id,worker_id,ts_second,opened) \
             VALUES(?,?,?,?) ON CONFLICT(run_id,worker_id,ts_second) DO NOTHING",
        )
        .bind(run_id)
        .bind(worker_id)
        .bind(ts_second)
        .bind(opened)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn connection_seconds(db: &Db, run_id: &str) -> sqlx::Result<Vec<ConnectionSecondRow>> {
    let rows = sqlx::query(
        "SELECT worker_id,ts_second,opened FROM run_connection_seconds \
         WHERE run_id = ? ORDER BY worker_id, ts_second",
    )
    .bind(run_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| ConnectionSecondRow {
            worker_id: r.get("worker_id"),
            ts_second: r.get("ts_second"),
            opened: r.get("opened"),
        })
        .collect())
}

/// 그 run이 새로 맺은 연결 수의 합. 구성원 줄이 없거나 세지 못하는 구성원이 있으면 `None`.
/// 조회 하나로 읽어 구성원 표와 합이 같은 순간의 값이다.
pub async fn opened_total(db: &Db, run_id: &str) -> sqlx::Result<Option<u64>> {
    let row = sqlx::query(
        "SELECT \
           (SELECT COUNT(*) FROM run_workers WHERE run_id = ?1) AS members, \
           (SELECT COUNT(*) FROM run_workers WHERE run_id = ?1 AND counts_connections = 0) AS blind, \
           (SELECT COALESCE(SUM(opened), 0) FROM run_connection_seconds WHERE run_id = ?1) AS opened",
    )
    .bind(run_id)
    .fetch_one(db)
    .await?;
    if row.get::<i64, _>("members") == 0 || row.get::<i64, _>("blind") != 0 {
        return Ok(None);
    }
    Ok(u64::try_from(row.get::<i64, _>("opened")).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::worker_health::insert_run_member;

    async fn mem() -> Db {
        crate::store::connect("sqlite::memory:").await.unwrap()
    }

    #[tokio::test]
    async fn first_row_wins() {
        let db = mem().await;
        insert_connection_seconds(&db, "R", "w1", &[(10, 3)])
            .await
            .unwrap();
        insert_connection_seconds(&db, "R", "w1", &[(10, 9)])
            .await
            .unwrap();
        assert_eq!(
            connection_seconds(&db, "R").await.unwrap(),
            vec![ConnectionSecondRow {
                worker_id: "w1".into(),
                ts_second: 10,
                opened: 3,
            }]
        );
    }

    #[tokio::test]
    async fn total_needs_every_member_to_count() {
        let db = mem().await;
        assert_eq!(opened_total(&db, "none").await.unwrap(), None);

        for w in ["w1", "w2"] {
            insert_run_member(&db, "A", w, true, true, None)
                .await
                .unwrap();
            insert_run_member(&db, "B", w, true, true, None)
                .await
                .unwrap();
        }
        insert_connection_seconds(&db, "A", "w1", &[(10, 3), (11, 2)])
            .await
            .unwrap();
        insert_connection_seconds(&db, "A", "w2", &[(10, 4)])
            .await
            .unwrap();
        assert_eq!(opened_total(&db, "A").await.unwrap(), Some(9));
        assert_eq!(opened_total(&db, "B").await.unwrap(), Some(0));

        insert_run_member(&db, "C", "w1", true, true, None)
            .await
            .unwrap();
        insert_run_member(&db, "C", "w2", true, false, None)
            .await
            .unwrap();
        insert_connection_seconds(&db, "C", "w1", &[(10, 3)])
            .await
            .unwrap();
        assert_eq!(opened_total(&db, "C").await.unwrap(), None);
    }
}
