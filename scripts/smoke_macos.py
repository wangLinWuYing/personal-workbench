"""Desktop smoke test with two synthetic projects and isolated, disposable targets."""
import hashlib
import json
import os
from pathlib import Path
import plistlib
import sqlite3
import subprocess
import tempfile
import time
import uuid


def candidate_bundle():
    target = Path(os.environ.get("CARGO_TARGET_DIR", "src-tauri/target"))
    return target / "release/bundle/macos/Personal Workbench.app"


def fixture(root):
    data = root / "data"
    data.mkdir()
    target = root / "target.m"
    target.write_text("""
#import <AppKit/AppKit.h>
int main(void) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        NSString *path = [NSBundle.mainBundle.bundlePath stringByAppendingString:@".started"];
        [@"ready" writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:nil];
        [NSTimer scheduledTimerWithTimeInterval:3 repeats:NO block:^(NSTimer *_) {
            [app terminate:nil];
        }];
        [app run];
    }
}
""")
    db = sqlite3.connect(data / "workspace.sqlite3")
    db.executescript("""
        CREATE TABLE projects(id TEXT PRIMARY KEY, root TEXT NOT NULL UNIQUE, document TEXT NOT NULL);
        CREATE TABLE current_project(singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                                     project TEXT REFERENCES projects(id) ON DELETE SET NULL);
    """)
    for name in ["Desk Alpha", "Desk Bravo"]:
        folder = root / name
        folder.mkdir()
        app = root / (name + ".app")
        binary = app / "Contents/MacOS/Probe"
        binary.parent.mkdir(parents=True)
        key = str(uuid.uuid4())
        (app / "Contents/Info.plist").write_bytes(plistlib.dumps({
            "CFBundleIdentifier": "local.workbench.probe." + key,
            "CFBundleName": name, "CFBundleExecutable": "Probe",
            "CFBundlePackageType": "APPL", "LSUIElement": True,
        }))
        subprocess.run(["xcrun", "clang", "-fobjc-arc", "-framework", "AppKit",
                        str(target), "-o", str(binary)], check=True)
        subprocess.run(["codesign", "--sign", "-", str(app)], check=True)
        plan = dict(id=str(uuid.uuid4()), name="Smoke " + name,
                    targets=[dict(kind="app", path=str(app), app=None)])
        config = dict(name=name, root=str(folder), resources=[], plans=[plan],
                      mode="fixed", pinned=plan["id"], next=None)
        doc = dict(id=key, revision=1, config=config, last=None, run=None, receipts={})
        db.execute("INSERT INTO projects VALUES(?,?,?)", (key, str(folder), json.dumps(doc)))
        if name == "Desk Alpha":
            db.execute("INSERT INTO current_project VALUES(1,?)", (key,))
    db.commit()
    db.close()
    return data


def launch(binary, data):
    env = dict(os.environ, WORKBENCH_TEST_DIR=str(data.resolve(strict=True)))
    env.pop("WORKBENCH_M0_EPHEMERAL", None)
    return subprocess.Popen([str(binary)], env=env)


def check_upgrade(data):
    """The v0 fixture must be preserved once, before any v7 writes or launches."""
    folder = data / "backups"
    snapshots = list(folder.glob("upgrade.*.sqlite3"))
    if len(snapshots) != 1 or any(folder.glob("*.partial")):
        raise RuntimeError("Expected exactly one completed upgrade snapshot")
    backup = snapshots[0]
    digest = hashlib.sha256(backup.read_bytes()).hexdigest()
    if not backup.name.endswith(f".{digest}.sqlite3"):
        raise RuntimeError("Upgrade snapshot digest mismatch")
    db = sqlite3.connect(backup.as_uri() + "?mode=ro", uri=True)
    try:
        if db.execute("PRAGMA user_version").fetchone() != (0,):
            raise RuntimeError("Snapshot must precede the migration")
        if db.execute("PRAGMA quick_check").fetchall() != [("ok",)] or db.execute(
                "PRAGMA foreign_key_check").fetchone():
            raise RuntimeError("Invalid upgrade snapshot")
        rows = db.execute("""SELECT document, id=(SELECT project FROM current_project)
                             FROM projects ORDER BY rowid""").fetchall()
        if len(rows) != 2:
            raise RuntimeError("Incomplete upgrade snapshot")
        for (document, active), name in zip(rows, ["Desk Alpha", "Desk Bravo"]):
            record = json.loads(document)
            if record["config"]["name"] != name or active != (name == "Desk Alpha") or record["run"]:
                raise RuntimeError("Upgrade snapshot lost original project state")
    finally:
        db.close()
    return backup.name


def check(data, interactive):
    db = sqlite3.connect((data / "workspace.sqlite3").as_uri() + "?mode=ro", uri=True)
    try:
        if db.execute("PRAGMA quick_check").fetchall() != [("ok",)]:
            raise RuntimeError("SQLite quick_check failed")
        if db.execute("PRAGMA foreign_key_check").fetchone():
            raise RuntimeError("Broken foreign key")
        if db.execute("PRAGMA user_version").fetchone()[0] != 7:
            raise RuntimeError("Missing selection migration")
        rows = db.execute("""SELECT document, id=(SELECT project FROM current_project),
                                    id=(SELECT previous FROM current_project)
                             FROM projects ORDER BY rowid""").fetchall()
        if len(rows) != 2:
            raise RuntimeError("Expected exactly two synthetic projects")
        for (document, active, previous), name, source in zip(
            rows, ["Desk Alpha", "Desk Bravo"], ["main", "quick"]
        ):
            project = json.loads(document)
            expected = "Desk Bravo" if interactive else "Desk Alpha"
            if project["config"]["name"] != name or active != (name == expected):
                raise RuntimeError(f"Unexpected selection for {name}")
            if bool(previous) != (interactive and name == "Desk Alpha"):
                raise RuntimeError(f"Unexpected previous selection for {name}")
            run = project["run"]
            if interactive:
                if not run or run["source"] != source or [r["status"] for r in run["items"]] != ["opened"]:
                    raise RuntimeError(f"Missing launch result from {source} for {name}")
                if not (data.parent / (name + ".app.started")).is_file():
                    raise RuntimeError(f"No target receipt for {name}")
            elif run:
                raise RuntimeError("Startup launched a project unexpectedly")
        if interactive:
            count = db.execute("SELECT count(*) FROM memory_entries WHERE kind='action' AND title LIKE '启动 · %'").fetchone()[0]
            if count != 2:
                raise RuntimeError("Expected one launch per project")
        return rows
    finally:
        db.close()


def smoke(interactive):
    bundle = candidate_bundle().resolve(strict=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    with tempfile.TemporaryDirectory(prefix="pwb-smoke-") as tmp:
        root = Path(tmp).resolve()
        data = fixture(root)
        # A separately running copy may share the build path. Keep the test
        # process identifiable by its own bundle path, including on restart.
        candidate = root / "Launch Check.app"
        subprocess.run(["ditto", bundle, candidate], check=True)
        binary = candidate / "Contents/MacOS/personal-workbench"
        print("Candidate:", candidate, flush=True)
        print("Test directory:", data, flush=True)
        saved = None
        snapshot = None
        for phase in ("startup", "restart"):
            start = time.monotonic()
            proc = launch(binary, data)
            try:
                print(phase, "PID", proc.pid, flush=True)
                # m0.sqlite3 is created only after the project store has opened.
                while not (data / "m0.sqlite3").exists():
                    if proc.poll() is not None or time.monotonic() - start > 20:
                        raise RuntimeError("Isolated store did not open")
                    time.sleep(0.005)
                if not saved:
                    print("Spawn to store initialization (ms):",
                          round((time.monotonic() - start) * 1000), flush=True)
                if interactive:
                    print(("Launch Alpha on the home page. Select Bravo (Cmd+1), open Quick via the Workbench menu "
                           "and press Return. Use Cmd+0 twice to return to Bravo without launching."
                           if not saved else "Verify Bravo is active and both launches appear.")
                          + " Quit this test instance with Cmd+Q.", flush=True)
                    if proc.wait(timeout=240):
                        raise RuntimeError("Candidate exited abnormally")
                else:
                    time.sleep(3)
                    if proc.poll() is not None:
                        raise RuntimeError("Unexpected exit")
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    proc.wait(timeout=10)
            current_snapshot = check_upgrade(data)
            if snapshot and current_snapshot != snapshot:
                raise RuntimeError("Upgrade snapshot replaced across restart")
            snapshot = current_snapshot
            current = check(data, interactive)
            if saved and current != saved:
                raise RuntimeError("Project state changed across restart")
            saved = current
        print("PASS: pre-upgrade snapshot, two projects, active selection, SQLite integrity and restart"
              + (", main and quick launch receipts" if interactive else ""))


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--interactive", action="store_true", help="exercise both UI launch paths")
    smoke(parser.parse_args().interactive)
