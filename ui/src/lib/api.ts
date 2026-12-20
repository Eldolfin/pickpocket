// Typed client for the server (crates/vtt-server/src/lib.rs).

export type Song = {
  id: string
  url: string
  title: string
  music: string
  arranged: string
  uploader: string
  video_title: string
  duration: number
  status: 'processing' | 'done' | 'error'
  warnings?: string[]
  error?: string | null
  pages: number
  thumbnail: string
  has_pdf: boolean
  running: boolean
  queued: boolean
}

export type Page = {
  index: number
  start: number
  end: number
  label: string
  image: string // relative to the song's files
  ocr: string
}

/** One playing of a bar in the video (seconds). */
export type BarTiming = { bar: number; start: number; end: number; page: number }

export type SongDetail = Song & { page_list: Page[]; tab: string; typst: string; preview: string[]; timings: BarTiming[] }

export type VersionKind = 'ocr' | 'edit' | 'restore' | 'backup'
export type Version = { id: string; time: number; kind: VersionKind; bars: number; current: boolean }

export type Stage = 'download' | 'pages' | 'ocr' | 'pdf'

export type JobEvent =
  | { stage: Stage; progress: number; meta?: Song; page?: Page; count?: number; warnings?: string[]; bars?: number; error?: string | null }
  | { stage: 'done' }
  | { stage: 'error'; error: string }
  | { stage: 'cancelled' }

export type JobStatus = 'queued' | 'running' | 'done' | 'error' | 'cancelled'

export type QueuedJob = { job: string; song: string; url: string; title: string; status: JobStatus; error: string | null }

async function json<T>(res: Response): Promise<T> {
  if (!res.ok) {
    let detail = res.statusText
    try {
      detail = (await res.json()).detail ?? detail
    } catch {}
    throw new Error(detail)
  }
  return res.json()
}

const put = (url: string, body: unknown) =>
  fetch(url, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })

export const api = {
  songs: () => fetch('/api/songs').then(json<Song[]>),
  song: (id: string) => fetch(`/api/songs/${id}`).then(json<SongDetail>),
  saveTab: (id: string, text: string) =>
    put(`/api/songs/${id}/tab`, { text }).then(json<{ error: string | null; preview: string[] }>),
  saveMeta: (id: string, meta: { title: string; music: string; arranged: string }) =>
    put(`/api/songs/${id}/meta`, meta).then(json<{ error: string | null }>),
  jobs: () => fetch('/api/jobs').then(json<QueuedJob[]>),
  removeJob: (job: string) => fetch(`/api/jobs/${job}`, { method: 'DELETE' }).then(json<{}>),
  clearJobs: () => fetch('/api/jobs', { method: 'DELETE' }).then(json<{}>),
  history: (id: string) => fetch(`/api/songs/${id}/history`).then(json<Version[]>),
  version: (id: string, version: string) =>
    fetch(`/api/songs/${id}/history/${version}`).then(json<{ id: string; time: number; kind: VersionKind; text: string }>),
  restore: (id: string, version: string) =>
    fetch(`/api/songs/${id}/history/${version}/restore`, { method: 'POST' }).then(
      json<{ error: string | null; preview: string[]; tab: string }>,
    ),
  remove: (id: string) => fetch(`/api/songs/${id}`, { method: 'DELETE' }).then(json<{}>),
  /** Queue videos (playlists expanded); `job` is null for songs already done. */
  start: (urls: string[], force = false, playlist = false) =>
    fetch('/api/jobs', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ urls, force, playlist }),
    }).then(json<{ jobs: { job: string | null; song: string }[] }>),
  events: (job: string, onEvent: (e: JobEvent) => void, onEnd: () => void) => {
    const es = new EventSource(`/api/jobs/${job}/events`)
    es.onmessage = (m) => onEvent(JSON.parse(m.data))
    es.onerror = () => {
      es.close()
      onEnd()
    }
    return () => es.close()
  },
}

export const file = (song: string, path: string, bust?: number) =>
  `/files/${song}/${path}${bust ? `?v=${bust}` : ''}`

export const fmtTime = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`
