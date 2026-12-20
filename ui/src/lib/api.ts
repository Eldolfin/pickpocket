// Typed client for the server (crates/vtt-server/src/lib.rs).

export type Song = {
  id: string
  url: string
  title: string
  music: string
  arranged: string
  tempo?: number | null
  time?: string
  tuning?: string
  capo?: number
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
}

export type Page = {
  index: number
  start: number
  end: number
  label: string
  image: string // relative to the song's files
  ocr: string
}

/** Sheet header fields, editable with the title/artist form. */
export type SongMeta = {
  title: string
  music: string
  arranged: string
  tempo: number | null
  time: string
  tuning: string
  capo: number
}

/** Tunings known to the sheet generator (crates/vtt-core/src/typst.rs `TUNINGS`). */
export const TUNINGS = [
  { key: 'standard', label: 'Standard (E A D G B E)' },
  { key: 'drop-d', label: 'Drop D (D A D G B E)' },
  { key: 'half-step-down', label: 'Eb Standard (Eb Ab Db Gb Bb Eb)' },
  { key: 'full-step-down', label: 'D Standard (D G C F A D)' },
  { key: 'open-g', label: 'Open G (D G D G B D)' },
  { key: 'open-d', label: 'Open D (D A D F# A D)' },
  { key: 'dadgad', label: 'DADGAD (D A D G A D)' },
]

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
  saveMeta: (id: string, meta: SongMeta) =>
    put(`/api/songs/${id}/meta`, meta).then(json<{ error: string | null }>),
  history: (id: string) => fetch(`/api/songs/${id}/history`).then(json<Version[]>),
  version: (id: string, version: string) =>
    fetch(`/api/songs/${id}/history/${version}`).then(json<{ id: string; time: number; kind: VersionKind; text: string }>),
  restore: (id: string, version: string) =>
    fetch(`/api/songs/${id}/history/${version}/restore`, { method: 'POST' }).then(
      json<{ error: string | null; preview: string[]; tab: string }>,
    ),
  active: () => fetch('/api/jobs').then(json<{ job: string; song: string; url: string }[]>),
  remove: (id: string) => fetch(`/api/songs/${id}`, { method: 'DELETE' }).then(json<{}>),
  start: (url: string, force = false) =>
    fetch('/api/jobs', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ url, force }),
    }).then(json<{ job: string | null; song: string }>),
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
