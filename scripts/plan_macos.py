"""Opt-in macOS UI test for the real, isolated day planner. Never requests access."""
from contextlib import closing, contextmanager
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time

from smoke_macos import candidate_bundle, check_upgrade, fixture, launch


def exercise(root):
    driver = root / "plan-drive"
    source = Path(__file__).with_suffix(".swift")
    subprocess.run(["xcrun", "swiftc", "-warnings-as-errors", source, "-o", driver], check=True)
    if subprocess.run([driver, "check"]).returncode:
        raise SystemExit(77)
    candidate = root / "Launch Check.app"
    subprocess.run(["ditto", candidate_bundle(), candidate], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", candidate], check=True)
    data = fixture(root)
    dbpath = data / "workspace.sqlite3"
    binary = candidate / "Contents/MacOS/personal-workbench"

    def rows(sql):
        with closing(sqlite3.connect(dbpath.as_uri() + "?mode=ro", uri=True)) as db:
            return db.execute(sql).fetchall()

    def expect(sql, expected):
        for _ in range(35):
            if rows(sql) == expected:
                return
            time.sleep(0.1)
        raise RuntimeError("Unexpected isolated database state: " + sql)

    @contextmanager
    def visit():
        proc = launch(binary, data)

        def send(label, role="AXButton", *values):
            if proc.poll() is not None:
                raise RuntimeError("Candidate quit early")
            subprocess.run([driver, str(proc.pid), candidate, role, label, *values],
                           timeout=12, check=True)
            time.sleep(0.42)

        try:
            time.sleep(2.6)
            yield send
        finally:
            if proc.poll() is None:
                try:
                    send("", "quit")
                    if proc.wait(timeout=8):
                        raise RuntimeError("Abnormal exit")
                finally:
                    if proc.poll() is None:
                        proc.terminate()
                        proc.wait(timeout=8)

    ordered = """SELECT e.detail FROM day_plan d JOIN memory_entries e ON d.note=e.id
                 WHERE e.done=0 ORDER BY d.position"""
    with visit() as send:
        for title in ["封面校对", "检查色样"]:
            send("添加待办")
            send("待办内容", "AXTextArea", title)
            send("加入今天")
        expect(ordered, [("封面校对",), ("检查色样",)])
        send("排到最前")
        expect(ordered, [("检查色样",), ("封面校对",)])
        send("以此待办开始")
        expect("SELECT task FROM focus_session", [("检查色样",)])
        send("完成待办", "AXCheckBox")
        expect(ordered, [("封面校对",)])
        send("收工小结")
        send("小结正文", "AXTextArea", "今天完成", "检查色样", "下次继续", "封面校对")
        send("关闭")
        send("Desk Bravo")
        expect("SELECT f.project=c.project FROM focus_session f,current_project c", [(0,)])
    backup = check_upgrade(data)
    with visit() as send:
        expect("SELECT f.project=c.project FROM focus_session f,current_project c", [(0,)])
        send("恢复待办", "AXCheckBox")
        expect(ordered, [("检查色样",), ("封面校对",)])
        send("移回待安排")
        expect(ordered, [("封面校对",)])
        send("安排到今天 · 检查色样")
        expect(ordered, [("封面校对",), ("检查色样",)])
    if check_upgrade(data) != backup or rows("PRAGMA foreign_key_check"):
        raise RuntimeError("Upgrade or integrity check failed")
    print("PASS: add, reorder, focus, complete, recap, switch, restart, undo, reschedule")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="pwb-plan-") as folder:
        exercise(Path(folder).resolve())
