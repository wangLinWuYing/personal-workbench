"""Alternate signed v7 bundles against the same disposable projects and real file edits."""
import argparse
from pathlib import Path
import plistlib
import sqlite3
import statistics
import subprocess
import tempfile
import time

from reconcile_macos import NAMES, measure, records
from smoke_macos import check, fixture, launch


def trial(app, data, iteration):
    start = time.monotonic()
    proc = launch(app / "Contents/MacOS/personal-workbench", data)
    try:
        while True:
            checked, entries = records(data)
            if checked and len(entries) >= iteration * 2:
                break
            if proc.poll() is not None or time.monotonic() - start > 30:
                raise RuntimeError("Timeout waiting for two project checkpoints")
            time.sleep(0.005)
        elapsed = round(1000 * (time.monotonic() - start), 1)
        time.sleep(0.4)
        if proc.poll() is not None:
            raise RuntimeError("Unexpected early exit")
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=10)
    check(data, False)
    with sqlite3.connect((data / "workspace.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
        counts = db.execute("""
            SELECT json_extract(document,'$.config.name'),
                   count(*), count(DISTINCT detail),
                   sum(source='catchup' AND title='修改文件'
                       AND instr(detail,json_extract(document,'$.config.name'))>0)
            FROM memory_entries JOIN projects ON project=projects.id
            WHERE kind='file' GROUP BY project ORDER BY 1""").fetchall()
        expected = [(name, iteration, iteration, iteration) for name in NAMES] if iteration else []
        if counts != expected:
            raise RuntimeError(f"Incorrect catch-up scope or duplicate records: {counts}")
    return elapsed


def index_trial(app, data, step):
    with sqlite3.connect(data / "workspace.sqlite3") as db:
        if not step:
            db.execute("""CREATE TABLE media_roots(
                id TEXT PRIMARY KEY,path TEXT NOT NULL UNIQUE,checked INTEGER,problem TEXT)""")
            db.execute("INSERT INTO media_roots(id,path) VALUES('fixture',?)",
                       (str(data.parent / "media"),))
        else:
            db.execute("UPDATE media_roots SET checked=NULL")
    start = time.monotonic()
    proc = launch(app / "Contents/MacOS/personal-workbench", data)
    try:
        with sqlite3.connect((data / "workspace.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
            while not db.execute("SELECT checked FROM media_roots").fetchone()[0]:
                if proc.poll() is not None or time.monotonic() - start > 20:
                    raise RuntimeError("Automatic media scan missing; check foreground visibility")
                time.sleep(0.01)
            elapsed = round(1000 * (time.monotonic() - start), 1)
            cpu, rss = measure(proc)
            print(f"host CPU {cpu:.2f}s, RSS {rss} KiB", flush=True)
            if db.execute("SELECT count(*),sum(bytes) FROM media_paths").fetchone() != (10000, step):
                raise RuntimeError("Incorrect file count or stale metadata")
            if step and db.execute("""SELECT count(*) FROM media_paths p JOIN media_links l
                                     ON p.asset=l.asset WHERE p.bytes=1""").fetchone()[0] != step:
                raise RuntimeError("Project links lost")
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=10)
    check(data, False)
    if not step:
        with sqlite3.connect(data / "workspace.sqlite3") as db:
            db.execute("""INSERT INTO media_links(asset,project)
                       SELECT id,(SELECT project FROM current_project) FROM media""")
    return elapsed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apps", nargs=2, type=Path, help="Local v7 builds supporting WORKBENCH_TEST_DIR")
    parser.add_argument("--media", action="store_true",
                        help="Measure the automatic media index with 10,000 linked files")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="desk-sparse-") as tmp:
        root = Path(tmp).resolve()
        data = fixture(root)
        apps = []
        for index, path in enumerate(args.apps):
            app = root / f"Load Check {index}.app"
            subprocess.run(["ditto", path.resolve(strict=True), app], check=True)
            subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
            apps.append(app)
        versions = {a: plistlib.loads((a / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
                    for a in apps}
        if args.media:
            media = root / "media"
            media.mkdir()
            for n in range(10000):
                (media / f"{n}.txt").touch()
            print("Media index of 10,000 files", flush=True)
        else:
            for name in NAMES:
                for n in range(5000):
                    (root / name / f"{name}-{n}.txt").touch()
            print("Created 10,000 empty files in two synthetic projects", flush=True)
        run = index_trial if args.media else trial
        print("Initial baseline ms", run(apps[0], data, 0), flush=True)
        timings = {a: [] for a in apps}
        step = 0
        for pair in range(6):
            for app in (apps if pair % 2 == 0 else apps[::-1]):
                step += 1
                if args.media:
                    (media / f"{step}.txt").write_text("x")
                else:
                    for name in NAMES:
                        (root / name / f"{name}-{step}.txt").write_text("changed")
                elapsed = run(app, data, step)
                print(step, versions[app], elapsed, "ms", flush=True)
                timings[app].append(elapsed)
        for app in apps:
            values = timings[app]
            print(versions[app], "median ms", statistics.median(values), "range", min(values), max(values))
        print("PASS 12 linked media edits" if args.media
              else "PASS 24 distinct offline modifications, no duplicates or wrong projects")


if __name__ == "__main__":
    main()
