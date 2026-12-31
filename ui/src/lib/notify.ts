import type { QueuedJob } from './api'

// Browser notifications when jobs finish while the tab is in the background (#22).

const supported = () => typeof window !== 'undefined' && 'Notification' in window

/** Ask for permission once, from a user action (submitting a job); never on page load. */
export function askPermission() {
  if (supported() && Notification.permission === 'default') Notification.requestPermission().catch(() => {})
}

const notified = new Set<string>()
let batch = { done: 0, failed: 0 }

const active = (j: QueuedJob) => j.status === 'queued' || j.status === 'running'

/**
 * Compare two snapshots of the queue and notify about jobs that just finished or failed.
 * Several jobs finishing in a row (a playlist, a batch of links) end with one summary
 * for the whole queue instead of one notification each.
 */
export function notifyFinished(before: QueuedJob[], after: QueuedJob[], open: (song: string) => void) {
  const ended = after.filter(
    (j) => (j.status === 'done' || j.status === 'error') && !notified.has(j.job) && before.some((b) => b.job === j.job && active(b)),
  )
  for (const j of ended) {
    notified.add(j.job)
    if (j.status === 'done') batch.done++
    else batch.failed++
  }
  const idle = !after.some(active)
  const total = batch.done + batch.failed
  const summary = idle && total > 1 ? { ...batch } : null
  if (idle) batch = { done: 0, failed: 0 }

  if (!ended.length || !supported() || Notification.permission !== 'granted') return
  if (!document.hidden && document.hasFocus()) return

  if (summary) {
    const body = summary.failed ? `${summary.done} done, ${summary.failed} failed` : `${summary.done} sheets ready`
    show('Queue finished', body, 'vtt-queue', () => {})
    return
  }
  for (const j of ended) {
    const title = j.title || j.song
    if (j.status === 'done') show('Tab ready', title, j.job, () => open(j.song))
    else show('Job failed', j.error ? `${title}: ${j.error}` : title, j.job, () => {})
  }
}

function show(title: string, body: string, tag: string, onclick: () => void) {
  try {
    const n = new Notification(title, { body, tag, icon: '/favicon.svg' })
    n.onclick = () => {
      window.focus()
      onclick()
      n.close()
    }
  } catch {
    // some browsers (Android Chrome) only allow notifications from a service worker
  }
}
