"""Exercise per-source refresh in a copied candidate with two synthetic roots."""
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time

from smoke_macos import candidate_bundle, fixture, launch


def state(db):
    return db.execute("""
        SELECT id,checked,problem,(SELECT count(*) FROM media_paths WHERE source=r.id)
        FROM media_roots r ORDER BY id""").fetchall()


def wait_for(db, proc, ready, seconds):
    start = time.monotonic()
    while time.monotonic() - start < seconds:
        if proc.poll() is not None:
            raise RuntimeError("Candidate closed before verification")
        current = state(db) if db.execute(
            "SELECT 1 FROM sqlite_master WHERE name='media_paths'"
        ).fetchone() else []
        if len(current) == 2 and ready(current):
            print("Verified", current, flush=True)
            return current
        time.sleep(0.15)
    raise RuntimeError(f"Timed out, last state {current}")


def main():
    with tempfile.TemporaryDirectory(prefix="desk-sources-") as tmp:
        root = Path(tmp).resolve()
        data = fixture(root)
        app = root / "Sources Check.app"
        subprocess.run(["ditto", candidate_bundle().resolve(strict=True), app], check=True)
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
        db = sqlite3.connect(data / "workspace.sqlite3")
        db.execute("CREATE TABLE media_roots(id TEXT PRIMARY KEY,path TEXT NOT NULL UNIQUE,checked INTEGER,problem TEXT)")
        for name in ["Atlas", "Birch"]:
            directory = root / name
            directory.mkdir()
            (directory / "before.txt").write_text(name)
            db.execute("INSERT INTO media_roots(id,path) VALUES(?,?)", (name, str(directory)))
        db.commit()
        proc = launch(app / "Contents/MacOS/personal-workbench", data)
        print("Candidate", proc.pid, app, flush=True)
        try:
            wait_for(db, proc, lambda rows: all(row[1] for row in rows), 120)
            input("Pause automatic scans in Library, then press Enter here.\n")
            initial = state(db)
            if [r[3] for r in initial] != [1, 1]:
                raise RuntimeError("Missing initial index")
            for name in ["Atlas", "Birch"]:
                (root / name / "new.txt").write_text(name)
            print("In Manage folders, refresh only Atlas.", flush=True)
            first = wait_for(db, proc, lambda rows: rows[0][3] == 2, 180)
            if first[1] != initial[1] or first[0][2]:
                raise RuntimeError("Refreshing Atlas affected Birch or failed")
            (root / "Birch").rename(root / "detached")
            print("Refresh Birch once. Its prior entry must remain while offline.", flush=True)
            offline = wait_for(db, proc, lambda rows: rows[1][2], 180)
            if offline[0] != first[0] or offline[1][3] != 1:
                raise RuntimeError("Offline scan changed the stored files")
            (root / "detached").rename(root / "Birch")
            print("Retry Birch. Close dialog and check four items. Quit the test instance.", flush=True)
            final = wait_for(db, proc, lambda rows: not rows[1][2] and rows[1][3] == 2, 180)
            if final[0] != first[0]:
                raise RuntimeError("Retry changed Atlas")
            if proc.wait(timeout=180):
                raise RuntimeError("Candidate failed to quit")
            if db.execute("PRAGMA foreign_key_check").fetchall():
                raise RuntimeError("Broken reference")
            print("PASS targeted refresh, offline retention and retry")
        finally:
            db.close()
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)


if __name__ == "__main__":
    main()
