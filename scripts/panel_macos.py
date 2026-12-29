"""Check focus, reuse and eviction from the real candidate's local event log."""
from pathlib import Path
import json
import sqlite3
import subprocess
import tempfile

from smoke_macos import fixture, launch


def verify(data):
    with sqlite3.connect((data / "m0.sqlite3").as_uri() + "?mode=ro", uri=True) as log:
        events = log.execute("""
            SELECT at,message FROM m0_events WHERE source='main' AND message LIKE '%快捷面板%'
            ORDER BY rowid""").fetchall()
    print("Panel focus events", events, flush=True)
    if len(events) < 5:
        raise RuntimeError("Need at least five panel openings from the main window")
    if events[0][1] != "已打开快捷面板":
        raise RuntimeError("No confirmed first focus")
    if any(msg != "已复用快捷面板" for _, msg in events[1:-1]):
        raise RuntimeError("Expected reuse and confirmed focus on every warm opening")
    if events[-1][0] - events[-2][0] < 30 or events[-1][1] != "已打开快捷面板":
        raise RuntimeError("No confirmed fresh window after idle eviction")
    with sqlite3.connect((data / "workspace.sqlite3").as_uri() + "?mode=ro", uri=True) as db:
        rows = db.execute("""
            SELECT document, id=(SELECT project FROM current_project),
                   id=(SELECT previous FROM current_project) FROM projects ORDER BY rowid""").fetchall()
        if len(rows) != 2 or [r[1:] for r in rows] != [(0, 1), (1, 0)]:
            raise RuntimeError("Expected Bravo active and Alpha previous")
        if any(json.loads(r[0])["run"] for r in rows):
            raise RuntimeError("Unexpected project launch")
    print(f"PASS {len(events)} focus receipts, warm reuse, destruction/reopen and A/B selection")


def main():
    app = Path("src-tauri/target/release/bundle/macos/Personal Workbench.app").resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="desk-panel-") as tmp:
        root = Path(tmp).resolve()
        data = fixture(root)
        candidate = root / "Panel Check.app"
        subprocess.run(["ditto", app, candidate], check=True)
        proc = launch(candidate / "Contents/MacOS/personal-workbench", data)
        try:
            print("Candidate", proc.pid, candidate, flush=True)
            print("Open with Cmd+K and close with Escape at least four times within 30s. "
                  "Alternate Cmd+1 and Cmd+2 in the main window. Check search reset and the first project. "
                  "End on Bravo (Cmd+1). After 35s closed, reopen with Cmd+K, Escape, then quit with Cmd+Q.",
                  flush=True)
            if proc.wait(timeout=600):
                raise RuntimeError("Candidate exited abnormally")
            verify(data)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)


if __name__ == "__main__":
    main()
