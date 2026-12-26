use rusqlite::Connection;
use serde::Serialize;

#[derive(Serialize, Debug)]
pub struct Event {
    at: i64,
    source: String,
    message: String,
}

pub struct History(Connection);
impl History {
    pub fn new(db: Connection) -> rusqlite::Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS m0_events(
        id INTEGER PRIMARY KEY, at INTEGER NOT NULL, source TEXT NOT NULL, message TEXT NOT NULL);",
        )?;
        Ok(Self(db))
    }
    pub fn add(&mut self, source: &str, message: &str) -> rusqlite::Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO m0_events(at,source,message) VALUES(unixepoch(),?1,?2)",
            [source, message],
        )?;
        tx.execute("DELETE FROM m0_events WHERE id NOT IN (SELECT id FROM m0_events ORDER BY id DESC LIMIT 40) OR at < unixepoch('now','-90 days')",[])?;
        tx.commit()
    }
    pub fn list(&self) -> rusqlite::Result<Vec<Event>> {
        let mut q=self.0.prepare("SELECT at,source,message FROM m0_events WHERE at >= unixepoch('now','-90 days') ORDER BY id DESC LIMIT 40")?;
        let rows = q.query_map([], |row| {
            Ok(Event {
                at: row.get(0)?,
                source: row.get(1)?,
                message: row.get(2)?,
            })
        })?;
        rows.collect()
    }
    pub fn clear(&self) -> rusqlite::Result<()> {
        self.0.execute("DELETE FROM m0_events", [])?;
        Ok(())
    }
}
#[test]
fn local_history_is_ordered_bounded_and_clearable() {
    let mut log = History::new(Connection::open_in_memory().unwrap()).unwrap();
    for i in 0..44 {
        log.add("project", &i.to_string()).unwrap()
    }
    let rows = log.list().unwrap();
    assert_eq!(rows.len(), 40);
    assert_eq!(rows[0].message, "43");
    log.clear().unwrap();
    assert!(log.list().unwrap().is_empty());
}

#[test]
fn expired_rows_are_hidden_and_pruned_on_write() {
    let mut log = History::new(Connection::open_in_memory().unwrap()).unwrap();
    log.0
        .execute_batch(
            "INSERT INTO m0_events(at,source,message)
        VALUES(unixepoch('now','-91 days'),'main','expired'),
              (unixepoch('now','-89 days'),'main','recent');",
        )
        .unwrap();
    let rows = log.list().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].message, "recent");
    log.add("main", "today").unwrap();
    let remaining: usize = log
        .0
        .query_row("SELECT count(*) FROM m0_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(remaining, 2);
}
