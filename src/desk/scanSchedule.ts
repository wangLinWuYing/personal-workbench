// Use wall time so that a suspended webview can catch up after sleep.
const interval = 60_000
export class ScanSchedule {
  private due: number
  private last: number
  paused = false

  constructor(now: number) {
    this.last = now
    this.due = now + 700
  }

  toggle(now: number) {
    this.paused = !this.paused
    if (!this.paused) this.due = now
  }

  step(now: number, visible: boolean, presented = false) {
    if (now < this.last) this.due = now
    this.last = now
    if (this.paused || (!visible && !presented)) return { scan: false }
    const scan = now >= this.due
    if (scan) this.due = now + interval
    // A native show can precede visibilitychange. Never poll a hidden view.
    return { scan, delay: visible ? this.due - now : undefined }
  }
}
