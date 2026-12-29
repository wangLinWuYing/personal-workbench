"""Observe only a synthetic Workbench process. Hide and restore it as prompted."""
import argparse
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time

from smoke_macos import fixture, launch


def observe(db, pid):
    cpu, rss = subprocess.check_output(
        ["ps", "-p", str(pid), "-o", "time=,rss="], text=True
    ).split()
    checks = db.execute("SELECT count(*),min(checked),sum(watching) FROM memory_state").fetchone()
    files = db.execute("SELECT count(*) FROM memory_entries WHERE kind='file'").fetchone()[0]
    assets = db.execute("SELECT checked,(SELECT count(*) FROM media_paths),problem FROM media_roots").fetchone()
    print(f"cpu={cpu} rss={rss}KiB checks={checks} files={files} media={assets}", flush=True)
    return assets


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=300)
    parser.add_argument("--check-pause", action="store_true",
                        help="Also verify pause, navigation and catch-up from the library")
    args = parser.parse_args()
    if args.seconds < 130:
        parser.error("Use at least 130 seconds to cover a complete reconciliation cycle.")
    app = Path("src-tauri/target/release/bundle/macos/Personal Workbench.app").resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="desk-idle-") as tmp:
        root = Path(tmp).resolve()
        candidate = root / "Standby Check.app"
        subprocess.run(["ditto", app, candidate], check=True)
        binary = candidate / "Contents/MacOS/personal-workbench"
        data = fixture(root)
        media = root / "media"
        media.mkdir()
        (media / "before.txt").write_text("initial")
        db = sqlite3.connect(data / "workspace.sqlite3")
        db.execute("CREATE TABLE media_roots(id TEXT PRIMARY KEY,path TEXT NOT NULL UNIQUE,checked INTEGER,problem TEXT)")
        db.execute("INSERT INTO media_roots(id,path) VALUES('test',?)", (str(media),))
        db.commit()
        proc = launch(binary, data)
        try:
            print("Candidate", proc.pid, root, flush=True)
            for _ in range(360):
                if proc.poll() is not None:
                    raise RuntimeError("Candidate failed to start")
                if db.execute("SELECT checked FROM media_roots").fetchone()[0]:
                    break
                time.sleep(0.5)
            initial = observe(db, proc.pid)
            if initial[1] != 1:
                raise RuntimeError("No initial scan — make sure the test window is visible")
            input("Close the test window with Cmd+W. Press Enter here when hidden.\n")
            start = time.monotonic()
            (media / "after.txt").write_text("while hidden")
            for elapsed in [*range(0, args.seconds, 15), args.seconds]:
                time.sleep(max(0, start + elapsed - time.monotonic()))
                if elapsed == 15:
                    for name in ("Desk Alpha", "Desk Bravo"):
                        for n in range(60):
                            (root / name / f"{name}-{n}.txt").write_text("change")
                print(round(time.monotonic() - start), end=" ")
                if observe(db, proc.pid) != initial:
                    raise RuntimeError("Media scanned while hidden")
            counts = db.execute("""
                SELECT json_extract(document,'$.config.name'),count(*),count(DISTINCT detail)
                FROM projects JOIN memory_entries ON project=projects.id
                WHERE kind='file' AND instr(detail,json_extract(document,'$.config.name'))>0
                GROUP BY projects.id ORDER BY 1""").fetchall()
            print("Project file records", counts, flush=True)
            if db.execute("SELECT count(*) FROM memory_entries WHERE kind='file'").fetchone()[0] != 120:
                raise RuntimeError("Extra or missing records")
            input("Restore via Workbench menu. Press Enter here once visible.\n")
            time.sleep(3)
            final = observe(db, proc.pid)
            if counts != [("Desk Alpha", 60, 60), ("Desk Bravo", 60, 60)] or final[1] != 2:
                raise RuntimeError("Missing records or resume scan")
            print("PASS background reconciliation and resumed media scan")
            if args.check_pause:
                input("Pause automatic scans in Library, then press Enter here.\n")
                paused = observe(db, proc.pid)
                if paused[1] != 2 or paused[2]:
                    raise RuntimeError("Expected two healthy files before pause")
                (media / "paused.txt").write_text("added during pause")
                print("Switch projects and return to Library. Checking after one scan period.", flush=True)
                time.sleep(65)
                if observe(db, proc.pid) != paused:
                    raise RuntimeError("Automatic scan ran while paused")
                input("Click resume in Library, then press Enter here.\n")
                time.sleep(2)
                resumed = observe(db, proc.pid)
                if resumed[1] != 3 or resumed[2] or resumed[0] <= paused[0]:
                    raise RuntimeError("Expected all three files after explicit catch-up")
                print("PASS pause and explicit catch-up")
        finally:
            db.close()
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)


if __name__ == "__main__":
    main()
