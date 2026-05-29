//! 上傳失敗的重試佇列，以 SQLite 持久化。FIFO；超過容量丟最舊。

use rusqlite::Connection;

pub struct Outbox {
    conn: Connection,
    cap: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub id: i64,
    pub table_name: String,
    pub payload: String,
}

impl Outbox {
    /// path 給 ":memory:" 則為記憶體資料庫（測試用）。
    pub fn open(path: &str, cap: u64) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "create table if not exists outbox (
                id integer primary key autoincrement,
                table_name text not null,
                payload text not null,
                created_at text not null
            );",
        )?;
        Ok(Self { conn, cap })
    }

    pub fn count(&self) -> rusqlite::Result<u64> {
        self.conn
            .query_row("select count(*) from outbox", [], |r| r.get::<_, i64>(0))
            .map(|n| n as u64)
    }

    /// 入列；若超過容量則刪最舊直到符合。
    pub fn enqueue(&self, table_name: &str, payload: &str, now_iso: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "insert into outbox (table_name, payload, created_at) values (?1, ?2, ?3)",
            (table_name, payload, now_iso),
        )?;
        while self.count()? > self.cap {
            self.conn
                .execute("delete from outbox where id = (select min(id) from outbox)", [])?;
        }
        Ok(())
    }

    /// 取最舊一筆（不刪除）。
    pub fn peek(&self) -> rusqlite::Result<Option<Queued>> {
        self.conn
            .query_row(
                "select id, table_name, payload from outbox order by id asc limit 1",
                [],
                |r| {
                    Ok(Queued {
                        id: r.get(0)?,
                        table_name: r.get(1)?,
                        payload: r.get(2)?,
                    })
                },
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })
    }

    /// 刪除指定 id（補傳成功後呼叫）。
    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute("delete from outbox where id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem(cap: u64) -> Outbox {
        Outbox::open(":memory:", cap).unwrap()
    }

    #[test]
    fn starts_empty() {
        assert_eq!(mem(10).count().unwrap(), 0);
    }

    #[test]
    fn enqueue_then_peek_is_fifo() {
        let o = mem(10);
        o.enqueue("readings", "A", "t1").unwrap();
        o.enqueue("readings", "B", "t2").unwrap();
        assert_eq!(o.count().unwrap(), 2);
        assert_eq!(o.peek().unwrap().unwrap().payload, "A");
    }

    #[test]
    fn delete_removes_peeked() {
        let o = mem(10);
        o.enqueue("readings", "A", "t1").unwrap();
        let q = o.peek().unwrap().unwrap();
        o.delete(q.id).unwrap();
        assert_eq!(o.count().unwrap(), 0);
        assert!(o.peek().unwrap().is_none());
    }

    #[test]
    fn cap_drops_oldest() {
        let o = mem(2);
        o.enqueue("readings", "A", "t1").unwrap();
        o.enqueue("readings", "B", "t2").unwrap();
        o.enqueue("readings", "C", "t3").unwrap();
        assert_eq!(o.count().unwrap(), 2);
        assert_eq!(o.peek().unwrap().unwrap().payload, "B");
    }
}
