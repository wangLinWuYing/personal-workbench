"""Exercise startup restoration in the signed app, without GUI or private data.

Only seed rows and enqueue restore requests while the disposable app is stopped.
The app itself produces the upgrade and rollback snapshots and applies restores.
"""
from contextlib import closing
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time

from smoke_macos import candidate_bundle, check, check_upgrade, fixture, launch


def exercise(root):
    data = fixture(root)
    bundle = root / "Launch Check.app"
    subprocess.run(["ditto", candidate_bundle(), bundle], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    db_path = data / "workspace.sqlite3"

    def boot():
        proc = launch(bundle / "Contents/MacOS/personal-workbench", data)
        try:
            deadline = time.monotonic() + 18
            while True:
                if proc.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError("Isolated application failed to start")
                if (data / "m0.sqlite3").exists():
                    with closing(sqlite3.connect(db_path)) as db:
                        if not db.execute("SELECT 1 FROM pending_restore").fetchone():
                            break
                time.sleep(0.1)
            time.sleep(2)
            if proc.poll() is not None:
                raise RuntimeError("Candidate quit during startup")
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)
        check(data, False)
        return check_upgrade(data)

    sql = """SELECT e.id,e.project,e.done,d.position,d.planned,d.completed
             FROM day_plan d JOIN memory_entries e ON e.id=d.note ORDER BY e.id"""
    schedule = "INSERT INTO pending_restore(singleton,backup) VALUES(1,?)"
    start = time.monotonic()
    key = boot()
    with closing(sqlite3.connect(db_path)) as db, db:
        (a,), (b,) = db.execute("SELECT id FROM projects ORDER BY rowid").fetchall()
        at = int(time.time())
        db.executemany("""INSERT INTO memory_entries(id,project,kind,source,title,detail,observed)
                          VALUES(?,?,'note','manual','待办','同名任务',?)""",
                       [("first", a, at), ("second", b, at)])
        db.executemany("INSERT INTO day_plan(note,position,planned) VALUES(?,?,?)",
                       [("first", -1, at - 86400), ("second", 1, at)])
        db.execute("UPDATE memory_entries SET done=1,edited=? WHERE id='second'", (at,))
    expected = [("first", a, 0, -1, at - 86400, None), ("second", b, 1, 1, at, at)]
    boot()
    with closing(sqlite3.connect(db_path)) as db, db:
        if db.execute(sql).fetchall() != expected:
            raise RuntimeError("Lost schedule on restart")
        db.execute(schedule, (key,))
    boot()
    with closing(sqlite3.connect(db_path)) as db, db:
        if db.execute(sql).fetchall():
            raise RuntimeError("Legacy restore retained schedule")
        rollback, = (data / "backups").glob("rollback.*.sqlite3")
        db.execute(schedule, (rollback.name,))
    boot()
    with closing(sqlite3.connect(db_path)) as db:
        if db.execute(sql).fetchall() != expected:
            raise RuntimeError("Rollback lost ownership, order or completion time")
        if db.execute("SELECT 1 FROM pending_restore").fetchone():
            raise RuntimeError("Restore request left pending")
    print(f"PASS: 4 launches, 2 projects, schedule, legacy restore and rollback in {time.monotonic()-start:.2f}s")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="pwb-restore-") as folder:
        exercise(Path(folder).resolve())
