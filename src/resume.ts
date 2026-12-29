// One native subscription per webview. A show request is authoritative even
// when the system webview hasn't delivered its visibility transition yet.
const resumed = new EventTarget()
export function presented() {
  resumed.dispatchEvent(new Event('resume'))
}
export function onResume(read: () => void) {
  resumed.addEventListener('resume', read)
  return () => resumed.removeEventListener('resume', read)
}
