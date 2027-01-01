// Only call in response to a direct user action. Keep the legacy selection
// inside the top dialog: document.body is inert while a modal is open.
export async function copyText(text: string, container: HTMLElement) {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text)
    return
  }
  const original = document.activeElement
  const field = document.createElement('textarea')
  field.value = text
  field.readOnly = true
  field.style.position = 'fixed'
  field.style.opacity = '0'
  container.appendChild(field)
  try {
    field.select()
    if (!document.execCommand('copy'))
      throw Error('复制失败，请选中文字手动复制')
  } finally {
    field.remove()
    if (original instanceof HTMLElement) original.focus({ preventScroll: true })
  }
}
