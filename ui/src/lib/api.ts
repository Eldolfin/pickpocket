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
  channel: string
  channel_url: string
  avatar: string // channel avatar image URL, '' if unknown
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
  added: number // Unix seconds
  favorite: boolean
  tags: string[]
  /** A newer reading of the video (history version id), not applied because the tab was edited by hand. */
  newer_reading?: string | null
  /** YouTube numbers, null for videos downloaded before they were recorded (until re-run). */
  youtube?: YouTubeStats | null
}

export type YouTubeStats = {
  views: number | null
  likes: number | null
  comments: number | null // how many the video has
  followers: number | null // channel subscribers
  uploaded: string // YYYY-MM-DD, '' if unknown
}
export type YouTubeData = YouTubeStats & { description: string; chapters: { start: number; title: string }[] }
/** A top comment of the video (untrusted text: render as text). */
export type Comment = { author: string; text: string; likes: number; time: number | null; pinned: boolean; hearted: boolean }

export type Page = {
  index: number
  start: number
  end: number
  label: string
  image: string // relative to the song's files
  ocr: string
  bars?: number[] // bar numbers shown on this page (missing for songs processed before)
}

/**
 * OCR confidence of one note of tab.txt: bar number, event and note indices (0-based). `page`
 * and `bbox` (x, y, w, h as fractions of the strip) locate it on a strip (missing for songs
 * processed before); `checked`: accepted in the review mode.
 */
export type NoteConfidence = {
  bar: number
  event: number
  note: number
  fret: number
  string: number
  dead?: boolean // a dead note (`x`, fret 0)
  confidence: number
  page?: number
  bbox?: [number, number, number, number]
  checked?: boolean
}
export type Confidence = { threshold: number; notes: NoteConfidence[] }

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

/** Tunings known to the sheet generator (crates/vtt-typst/src/lib.rs `TUNINGS`). */
export const TUNINGS = [
  { key: 'standard', label: 'Standard (E A D G B E)' },
  { key: 'drop-d', label: 'Drop D (D A D G B E)' },
  { key: 'half-step-down', label: 'Eb Standard (Eb Ab Db Gb Bb Eb)' },
  { key: 'full-step-down', label: 'D Standard (D G C F A D)' },
  { key: 'open-g', label: 'Open G (D G D G B D)' },
  { key: 'open-d', label: 'Open D (D A D F# A D)' },
  { key: 'dadgad', label: 'DADGAD (D A D G A D)' },
]

/** One playing of a bar in the video (seconds). `notes`: when each slot (note or chord)
 * of the bar starts, refined on the audio when possible (missing for older songs). */
export type BarTiming = { bar: number; start: number; end: number; page: number; notes?: number[] }

export type SongDetail = Song & {
  page_list: Page[]
  tab: string
  typst: string
  preview: string[]
  timings: BarTiming[]
  confidence: Confidence | null
  youtube?: YouTubeData | null
  comments?: Comment[]
}

export type VersionKind = 'ocr' | 'edit' | 'restore' | 'backup'
export type Version = { id: string; time: number; kind: VersionKind; bars: number; current: boolean }

export type Stage = 'download' | 'pages' | 'ocr' | 'pdf'

export type JobEvent =
  | {
      stage: Stage
      progress: number
      eta?: number // estimated seconds left in this stage
      meta?: Song
      page?: Page
      count?: number
      warnings?: string[]
      bars?: number
      error?: string | null
    }
  | { stage: 'done' }
  | { stage: 'error'; error: string; hint?: string | null; details?: string | null }
  | { stage: 'cancelled' }

export type JobStatus = 'queued' | 'running' | 'done' | 'error' | 'cancelled'

/** `update`: an automatic update of a library song to the running pipeline version. */
export type QueuedJob = { job: string; song: string; url: string; title: string; status: JobStatus; error: string | null; update?: boolean }

/** Automatic updates of songs made by an older pipeline version. `locked`: turned off on the server. */
export type Updates = { enabled: boolean; locked: boolean; version: string; pending: number }

export type Dependency = {
  name: string
  purpose: string
  ok: boolean
  required: boolean // otherwise optional or fetched on demand
  version: string | null
  path: string | null
  detail: string | null
  hint: string | null
}

// a pipeline run, from `work/jobs.jsonl` (newest first)
export type JobRecord = {
  song: string
  url: string
  title: string
  started: number // unix seconds
  seconds: number
  status: 'done' | 'error'
  stages: { stage: Stage; seconds: number }[]
  pages: number | null
  bars: number | null
  warnings: string[]
  error: string | null
}

export type Health = {
  status: 'ok' | 'degraded'
  version: string
  ocr: string
  dependencies: Dependency[]
  recent_jobs: JobRecord[]
}

export type Commit = { sha: string; subject: string; date: string }

/** Written by deploy/local/deploy.sh (the always-on instance's watcher). */
export type DeployStatus = {
  /** Latest commit of master on GitHub, as of `checked` (unix seconds). */
  latest: Commit
  checked: number
  /** Commits of master the running image is behind. */
  behind: number | null
  /** What the watcher is doing about `latest`. */
  state: 'idle' | 'building' | 'deploying' | 'failed'
}

export type VersionInfo = { commit: Commit | null; dirty: boolean; deploy: DeployStatus | null }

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
    put(`/api/songs/${id}/tab`, { text }).then(
      json<{ error: string | null; preview: string[]; learned?: { added: number; removed: number } }>,
    ),
  saveMeta: (id: string, meta: SongMeta) =>
    put(`/api/songs/${id}/meta`, meta).then(json<{ error: string | null }>),
  /** Mark a note of confidence.json as checked (review mode). */
  checkNote: (id: string, n: NoteConfidence, checked = true) =>
    put(`/api/songs/${id}/checked`, { bar: n.bar, event: n.event, note: n.note, fret: n.fret, string: n.string, dead: n.dead, checked }).then(
      json<{ checked: boolean }>,
    ),
  jobs: () => fetch('/api/jobs').then(json<QueuedJob[]>),
  removeJob: (job: string) => fetch(`/api/jobs/${job}`, { method: 'DELETE' }).then(json<{}>),
  clearJobs: () => fetch('/api/jobs', { method: 'DELETE' }).then(json<{}>),
  health: () => fetch('/api/health').then(json<Health>),
  updates: () => fetch('/api/updates').then(json<Updates>),
  setUpdates: (enabled: boolean) => put('/api/updates', { enabled }).then(json<Updates>),
  dismissReading: (id: string) => fetch(`/api/songs/${id}/newer-reading`, { method: 'DELETE' }).then(json<{}>),
  appVersion: () => fetch('/api/version').then(json<VersionInfo>),
  saveLibrary: (id: string, lib: { favorite: boolean; tags: string[] }) =>
    put(`/api/songs/${id}/library`, lib).then(json<{ favorite: boolean; tags: string[] }>),
  history: (id: string) => fetch(`/api/songs/${id}/history`).then(json<Version[]>),
  version: (id: string, version: string) =>
    fetch(`/api/songs/${id}/history/${version}`).then(json<{ id: string; time: number; kind: VersionKind; text: string }>),
  restore: (id: string, version: string) =>
    fetch(`/api/songs/${id}/history/${version}/restore`, { method: 'POST' }).then(
      json<{ error: string | null; preview: string[]; tab: string }>,
    ),
  /** Unpack a backup zip (from `exportUrl`); songs already there are skipped unless `replace`. */
  import: (zip: Blob, replace = false) =>
    fetch(`/api/import?replace=${replace}`, { method: 'POST', headers: { 'content-type': 'application/zip' }, body: zip }).then(
      json<{ imported: string[]; skipped: string[] }>,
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

/** Backup zip of one song, or of the whole library (without the videos). */
export const exportUrl = (song?: string) => (song ? `/api/songs/${song}/export` : '/api/export')

export const file = (song: string, path: string, bust?: number) =>
  `/files/${song}/${path}${bust ? `?v=${bust}` : ''}`

/** A remaining time, rounded: `5s`, `40s`, `2 min`. */
export const fmtEta = (s: number) =>
  s < 10 ? `${Math.max(1, Math.ceil(s))}s` : s < 60 ? `${Math.ceil(s / 5) * 5}s` : `${Math.ceil(s / 60)} min`

export const fmtTime = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`
const compact = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 1 })
/** A count in short form (12K, 3.4M). */
export const fmtCount = (n: number) => compact.format(n)
