"""Compare unattended file reconciliation and offline catch-up using only disposable projects."""
import argparse
import json
import plistlib
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time

from smoke_macos import fixture, launch


NAMES = ("Desk Alpha", "Desk Bravo")


def add(root, phase, count):
    for project in NAMES:
        for n in range(count):
            (root / project / f"{project}-{phase}-{n}.txt").write_text(phase)


def records(data):
    with sqlite3.connect((data / "workspace.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
        if not db.execute("SELECT 1 FROM sqlite_master WHERE name='memory_state'").fetchone():
            return None, []
        checked = db.execute("SELECT count(*), min(checked) FROM memory_state WHERE checked IS NOT NULL").fetchone()
        rows = db.execute("""
            SELECT p.document, m.detail, m.source
            FROM memory_entries m LEFT JOIN projects p ON m.project=p.id
            WHERE kind='file'""").fetchall()
        return checked[1] if checked[0] == 2 else None, rows


def verify(rows, online, offline):
    seen = set()
    for doc, detail, source in rows:
        name = json.loads(doc)["config"]["name"]
        if name not in NAMES or name not in detail or detail in seen:
            raise RuntimeError("Unexpected project, filename or duplicate file event")
        if "-offline-" in detail and source != "catchup":
            raise RuntimeError("Offline change not marked as catch-up")
        seen.add(detail)
    expected = {f"{name}-{phase}-{n}.txt" for name in NAMES
                for phase, count in (("online", online), ("offline", offline)) for n in range(count)}
    if seen != expected:
        raise RuntimeError(f"Missing or extra entries: {len(expected - seen)} missing, {len(seen - expected)} extra")


def measure(proc):
    cpu, rss = subprocess.check_output(["ps", "-p", str(proc.pid), "-o", "time=,rss="], text=True).split()
    seconds = 0.0
    for part in cpu.split(":"):
        seconds = seconds * 60 + float(part)
    return seconds, int(rss)


def run(app, root, duration):
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    version = plistlib.loads((app / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
    binary = app / "Contents/MacOS/personal-workbench"
    data = fixture(root)
    for restart in (False, True):
        start = time.monotonic()
        proc = launch(binary, data)
        try:
            print(version, "restart" if restart else "start", proc.pid, root, flush=True)
            while True:
                checked, rows = records(data)
                if checked and (not restart or len(rows) >= 160):
                    break
                if proc.poll() is not None or time.monotonic() - start > 25:
                    raise RuntimeError("Failed to reconcile both projects on startup")
                time.sleep(0.05)
            print(version, "startup reconciliation ms", round((time.monotonic() - start)*1000), flush=True)
            if restart:
                time.sleep(2)
                verify(records(data)[1], 60, 20)
                print(version, "PASS 120 online + 40 offline, no duplicates or cross-project entries", flush=True)
                return
            start = time.monotonic()
            cpu, rss = measure(proc)
            for elapsed in [*range(0, duration, 15), duration]:
                time.sleep(max(0, start + elapsed - time.monotonic()))
                if elapsed == 15:
                    add(root, "online", 60)
                latest, rows = records(data)
                current, size = measure(proc)
                print(version, elapsed, "s cpu delta", round(current-cpu, 2), "rss KiB", rss, size,
                      "records", len(rows), "checkpoint delta", latest-checked, flush=True)
            if latest - checked < 115:
                raise RuntimeError("No periodic reconciliation observed")
            verify(rows, 60, 0)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)
        add(root, "offline", 20)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, default=Path("src-tauri/target/release/bundle/macos/Personal Workbench.app"))
    parser.add_argument("--seconds", type=int, default=150)
    args = parser.parse_args()
    if args.seconds < 130:
        parser.error("Use at least 130s for a full reconciliation cycle")
    with tempfile.TemporaryDirectory(prefix="desk-reconcile-") as tmp:
        run(args.app.resolve(strict=True), Path(tmp).resolve(), args.seconds)
