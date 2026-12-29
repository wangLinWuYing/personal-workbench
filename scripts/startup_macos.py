"""Alternate two local builds on identical fresh two-project fixtures."""
from pathlib import Path
import argparse
import plistlib
import statistics
import subprocess
import tempfile
import time

from smoke_macos import check, fixture, launch
from reconcile_macos import records


def trial(app):
    with tempfile.TemporaryDirectory(prefix="desk-start-") as tmp:
        data = fixture(Path(tmp).resolve())
        start = time.monotonic()
        proc = launch(app / "Contents/MacOS/personal-workbench", data)
        try:
            deadline = start + 20
            while not (data / "m0.sqlite3").exists():
                if proc.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError("Missing isolated store")
                time.sleep(0.005)
            store = time.monotonic() - start
            while not records(data)[0]:
                if proc.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError("Missing project checkpoints")
                time.sleep(0.01)
            ready = time.monotonic() - start
            time.sleep(1)
            if proc.poll() is not None:
                raise RuntimeError("Unexpected candidate exit")
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)
        check(data, False)
        return round(store * 1000), round(ready * 1000)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apps", type=Path, nargs=2, help="Two local v7 builds supporting WORKBENCH_TEST_DIR")
    args = parser.parse_args()
    apps = [app.resolve(strict=True) for app in args.apps]
    samples = {app: [] for app in apps}
    versions = {}
    for app in apps:
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
        versions[app] = plistlib.loads((app / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
    print("store ms, first reconciliation ms", flush=True)
    for index in range(6):
        for app in (apps if index % 2 == 0 else apps[::-1]):
            sample = trial(app)
            samples[app].append(sample)
            print(index+1, versions[app], sample, flush=True)
    for app in apps:
        columns = list(zip(*samples[app]))
        print(versions[app], "median", [statistics.median(c) for c in columns],
              "ranges", [(min(c),max(c)) for c in columns])
