// Records the README demo (docs/demo/demo.mp4 + demo.webp) with Playwright against a local
// `video-to-tab serve` on a temporary copy of the sample song in ./sample. No YouTube
// download: the job progress is replayed from the sample's pages (see `jobEvents`), the
// rest is the real app and server. See README.md here.
//
//   node record.mjs [--theme both|dark|light] [--port 8790] [--keep]

import { spawn, spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from 'playwright'

const HERE = path.dirname(fileURLToPath(import.meta.url))
const ROOT = path.resolve(HERE, '../..')
const SAMPLE = path.join(HERE, 'sample')
const OUT = path.join(ROOT, 'docs/demo')
const SONG = 'K_PrJNNpZLY'
const VIEW = { width: 1440, height: 900 }

const arg = (name, dflt) => {
  const i = process.argv.indexOf(`--${name}`)
  return i < 0 ? dflt : process.argv[i + 1]
}
const PORT = Number(arg('port', process.env.DEMO_PORT ?? 8790))
const THEMES = { dark: ['dark'], light: ['light'], both: ['dark', 'light'] }[arg('theme', 'both')]
const KEEP = process.argv.includes('--keep')
if (!THEMES) throw new Error('--theme: dark, light or both')
if (PORT === 8737) throw new Error('8737 is the always-on instance: use another port')

const TMP = fs.mkdtempSync(path.join(fs.realpathSync(process.env.TMPDIR ?? '/tmp'), 'vtt-demo-'))
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const log = (...a) => console.log('[demo]', ...a)

function run(cmd, args, opts = {}) {
  log('$', cmd, args.join(' '))
  const r = spawnSync(cmd, args, { stdio: 'inherit', ...opts })
  if (r.status !== 0) throw new Error(`${cmd} failed (${r.status})`)
}

// ---------------------------------------------------------------- build

/** The current UI, built into a temp dir (served by Playwright: the embedded build may lag). */
function buildUi() {
  if (process.env.DEMO_UI) return path.resolve(process.env.DEMO_UI)
  const dir = path.join(TMP, 'ui')
  run('npx', ['vite', 'build', '--outDir', dir, '--emptyOutDir', '--logLevel', 'warn'], { cwd: path.join(ROOT, 'ui') })
  return dir
}

function binary() {
  if (process.env.VTT_BIN) return process.env.VTT_BIN
  run('cargo', ['build', '--release', '-p', 'vtt-cli'], { cwd: ROOT })
  return path.join(process.env.CARGO_TARGET_DIR ?? path.join(ROOT, 'target'), 'release/video-to-tab')
}

async function startServer(bin) {
  const work = path.join(TMP, 'work')
  fs.cpSync(SAMPLE, work, { recursive: true })
  const server = spawn(bin, ['serve', '-o', work, '--port', String(PORT), '--no-browser'], {
    stdio: ['ignore', 'ignore', 'inherit'],
    env: { ...process.env, RUST_LOG: 'warn' },
  })
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`http://localhost:${PORT}/api/songs`)).ok) return server
    } catch {}
    await sleep(100)
  }
  server.kill()
  throw new Error(`the server did not start on port ${PORT}`)
}

// ---------------------------------------------------------------- the fake job

/** Progress events like the pipeline's (`[ms, event]`), built from the sample song. */
function jobEvents() {
  const dir = path.join(SAMPLE, SONG)
  const meta = JSON.parse(fs.readFileSync(path.join(dir, 'meta.json'), 'utf8'))
  const pages = JSON.parse(fs.readFileSync(path.join(dir, 'pages.json'), 'utf8'))
  const bars = fs.readFileSync(path.join(dir, 'tab.txt'), 'utf8').split('\n').filter((l) => l.startsWith('bar')).length
  const ev = []
  let t = 0
  const at = (dt, e) => ev.push([(t += dt), e])
  at(0, { stage: 'download', progress: 0 })
  for (let i = 1; i <= 8; i++) at(220, { stage: 'download', progress: i / 8, eta: (8 - i) * 0.25 })
  at(150, { stage: 'download', progress: 1, meta: { ...meta, status: 'processing' } })
  const PAGES_MS = 6500
  at(100, { stage: 'pages', progress: 0, eta: PAGES_MS / 1000 })
  let done = 0
  for (const p of pages) {
    const f = Math.min(1, p.end / meta.duration)
    const name = path.basename(p.strip)
    const { playhead, ...page } = p
    at((f - done) * PAGES_MS * 0.5, { stage: 'pages', progress: f * 0.97, eta: (1 - f) * PAGES_MS / 1000 })
    at((f - done) * PAGES_MS * 0.5, { stage: 'pages', progress: f, page: { ...page, image: `frames/${name}` } })
    done = f
  }
  at(300, { stage: 'pages', progress: 1, count: pages.length, warnings: [] })
  at(100, { stage: 'ocr', progress: 0, eta: 2 })
  at(1900, { stage: 'ocr', progress: 1, bars })
  at(100, { stage: 'pdf', progress: 0, eta: 1 })
  at(900, { stage: 'pdf', progress: 1, error: null })
  at(150, { stage: 'done' })
  return ev
}

// ---------------------------------------------------------------- in-page helpers

// A visible cursor (headless has none), click ripples, the demo job's event stream, and no
// real fullscreen (the overlay would hide the cursor).
function pageSetup({ events }) {
  const RealEventSource = window.EventSource
  window.EventSource = function (url, opts) {
    if (!String(url).includes('/api/jobs/demo/events')) return new RealEventSource(url, opts)
    const es = { onmessage: null, onerror: null, close() { this.closed = true } }
    const t0 = performance.now()
    ;(async () => {
      for (const [ms, e] of events) {
        const wait = t0 + ms - performance.now()
        if (wait > 0) await new Promise((r) => setTimeout(r, wait))
        if (es.closed) return
        if (e.stage === 'done') await window.demoJobDone()
        es.onmessage?.({ data: JSON.stringify(e) })
      }
    })()
    return es
  }
  window.demoScroll = (el, y, ms) => {
    const from = el.scrollTop
    const t0 = performance.now()
    return new Promise((done) => {
      const step = (now) => {
        const t = Math.min(1, (now - t0) / ms)
        el.scrollTop = from + (y - from) * (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2)
        if (t < 1) requestAnimationFrame(step)
        else done()
      }
      requestAnimationFrame(step)
    })
  }
  Element.prototype.requestFullscreen = function () {
    return Promise.resolve()
  }
  addEventListener('DOMContentLoaded', () => {
    const c = document.createElement('div')
    c.id = 'demo-cursor'
    c.innerHTML =
      '<svg width="22" height="24" viewBox="0 0 22 24"><path d="M2 1.5 L2 19 L6.6 14.8 L9.6 21.6 L12.8 20.2 L9.9 13.6 L16 13.4 Z" fill="#fff" stroke="#111" stroke-width="1.4" stroke-linejoin="round"/></svg>'
    Object.assign(c.style, {
      position: 'fixed', left: '0', top: '0', zIndex: '2147483647', pointerEvents: 'none',
      transform: 'translate(-100px,-100px)', filter: 'drop-shadow(0 1px 2px rgb(0 0 0 / .35))',
    })
    document.documentElement.append(c)
    let x = -100, y = -100
    addEventListener('mousemove', (e) => {
      x = e.clientX
      y = e.clientY
      c.style.transform = `translate(${x - 2}px,${y - 1}px)`
    }, true)
    addEventListener('mousedown', () => {
      const r = document.createElement('div')
      Object.assign(r.style, {
        position: 'fixed', left: `${x - 14}px`, top: `${y - 14}px`, width: '28px', height: '28px', borderRadius: '50%',
        border: '2px solid rgb(255 255 255 / .9)', boxShadow: '0 0 0 1px rgb(0 0 0 / .25)', zIndex: '2147483646',
        pointerEvents: 'none', transition: 'transform .45s ease-out, opacity .45s ease-out', transform: 'scale(.4)',
      })
      document.documentElement.append(r)
      requestAnimationFrame(() => requestAnimationFrame(() => Object.assign(r.style, { transform: 'scale(1.4)', opacity: '0' })))
      setTimeout(() => r.remove(), 600)
    }, true)
  })
}

// ---------------------------------------------------------------- recording

/** Every painted frame, with its time, through the DevTools screencast (sharper than recordVideo). */
async function screencast(page, dir) {
  fs.mkdirSync(dir, { recursive: true })
  const cdp = await page.context().newCDPSession(page)
  const frames = []
  cdp.on('Page.screencastFrame', async ({ data, metadata, sessionId }) => {
    const file = path.join(dir, `${String(frames.length).padStart(5, '0')}.jpg`)
    frames.push({ file, t: metadata.timestamp })
    fs.writeFileSync(file, Buffer.from(data, 'base64'))
    await cdp.send('Page.screencastFrameAck', { sessionId }).catch(() => {})
  })
  await cdp.send('Page.startScreencast', { format: 'jpeg', quality: 92, everyNthFrame: 1, maxWidth: VIEW.width, maxHeight: VIEW.height })
  return {
    frames,
    async stop() {
      await cdp.send('Page.stopScreencast')
      return Date.now() / 1000
    },
  }
}

/** Mouse moves with easing, typing at a human pace. */
function human(page) {
  let pos = { x: VIEW.width * 0.62, y: VIEW.height * 0.72 }
  const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2)
  const h = {
    async moveTo(x, y, ms) {
      const d = Math.hypot(x - pos.x, y - pos.y)
      ms ??= Math.min(1100, 350 + d * 0.9)
      // by the clock: each move takes a few ms of its own
      const from = pos
      const t0 = Date.now()
      for (let t = 0; t < 1; ) {
        await sleep(12)
        t = Math.min(1, (Date.now() - t0) / ms)
        const k = ease(t)
        await page.mouse.move(from.x + (x - from.x) * k, from.y + (y - from.y) * k)
      }
      pos = { x, y }
    },
    async to(locator, { dx = 0.5, dy = 0.5 } = {}) {
      await locator.scrollIntoViewIfNeeded()
      const b = await locator.boundingBox()
      if (!b) throw new Error(`not visible: ${locator}`)
      await h.moveTo(b.x + b.width * dx, b.y + b.height * dy)
    },
    async click(locator, opts) {
      await h.to(locator, opts)
      await sleep(140)
      await page.mouse.down()
      await sleep(70)
      await page.mouse.up()
    },
    async type(text, cps = 16) {
      let next = Date.now()
      for (const ch of text) {
        if (ch === '\n') await page.keyboard.press('Enter')
        else await page.keyboard.type(ch)
        next += 1000 / cps + ((ch.charCodeAt(0) * 37) % 25)
        await sleep(next - Date.now())
      }
    },
    /** Smooth scroll of the page, or of `box` (a scrollable element's locator). */
    async scroll(y, ms = 900, box = null) {
      if (box) await box.evaluate((el, [y, ms]) => window.demoScroll(el, y, ms), [y, ms])
      else await page.evaluate(([y, ms]) => window.demoScroll(document.scrollingElement, y, ms), [y, ms])
    },
  }
  return h
}

/** Images loaded, fonts ready (not `networkidle`: the YouTube player never goes idle). */
async function settle(page, ms = 600) {
  await page.waitForFunction(() => document.fonts.status === 'loaded' && [...document.images].every((i) => i.complete), null, { timeout: 30000 })
  await sleep(ms)
}

/** A view (re)loading, YouTube player included: fast-forwarded so it doesn't flicker. */
async function loading(page, speed) {
  speed(6)
  const iframe = page.locator('iframe[src*="youtube"]')
  await iframe.waitFor()
  const frame = await (await iframe.elementHandle()).contentFrame()
  await frame?.waitForLoadState('load')
  await settle(page, 800)
  speed(1)
}

async function record(browser, uiDir, theme) {
  const base = `http://localhost:${PORT}`
  const context = await browser.newContext({ viewport: VIEW, deviceScaleFactor: 1, colorScheme: theme, locale: 'en-US', reducedMotion: 'no-preference' })
  await context.addInitScript(() => localStorage.setItem('vtt.sort', 'added'))
  await context.addInitScript(pageSetup, { events: jobEvents() })

  // the job: queued, followed, then done (the song only shows up in the library once done)
  const job = { status: null, finished: false }
  await context.exposeFunction('demoJobDone', () => {
    job.status = 'done'
    job.finished = true
  })
  await context.route(`${base}/api/jobs**`, async (route) => {
    const req = route.request()
    if (req.method() === 'POST') {
      job.status = 'running'
      return route.fulfill({ json: { jobs: [{ job: 'demo', song: SONG }] } })
    }
    if (req.method() === 'DELETE') {
      job.status = null
      return route.fulfill({ json: {} })
    }
    const meta = JSON.parse(fs.readFileSync(path.join(SAMPLE, SONG, 'meta.json'), 'utf8'))
    const list = job.status ? [{ job: 'demo', song: SONG, url: meta.url, title: meta.title, status: job.status, error: null }] : []
    return route.fulfill({ json: list })
  })
  await context.route(`${base}/api/songs`, async (route) => {
    const res = await route.fetch()
    const songs = await res.json()
    route.fulfill({ response: res, json: job.finished ? songs : songs.filter((s) => s.id !== SONG) })
  })
  // the freshly built UI instead of the binary's embedded one
  await context.route(/^http:\/\/localhost:\d+\/(?!api\/|files\/)/, (route) => {
    const p = new URL(route.request().url()).pathname
    const file = path.join(uiDir, p === '/' ? 'index.html' : decodeURIComponent(p))
    if (!file.startsWith(uiDir) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) return route.fulfill({ status: 404 })
    route.fulfill({ path: file })
  })

  const page = await context.newPage()
  const me = human(page)

  // pre-warm: load every view once so fonts, images and the player are cached
  await page.goto(`${base}/#/song/${SONG}/sheet`)
  await page.getByRole('button', { name: 'Teleprompter' }).waitFor()
  await settle(page)
  for (const tab of ['edit', 'sheet']) {
    await page.goto(`${base}/#/song/${SONG}/${tab}`)
    await settle(page)
  }
  await page.goto(`${base}/#/`)
  await page.reload()
  await page.getByRole('heading', { name: /Turn a YouTube guitar lesson/ }).waitFor()
  await settle(page)
  await page.mouse.move(VIEW.width * 0.62, VIEW.height * 0.72)
  await sleep(500)

  const frames = path.join(TMP, `frames-${theme}`)
  const cast = await screencast(page, frames)
  const marks = [] // [time, speed]: from `time` on, play `speed` times faster
  const speed = (k) => marks.push([Date.now() / 1000, k])
  const chapters = [] // [time, name], to print the timeline
  const chapter = (name) => chapters.push([Date.now() / 1000, name])
  speed(1)
  await sleep(700)

  // 1. paste a link
  chapter('paste a link')
  const input = page.getByRole('textbox', { name: /YouTube links/ })
  await me.click(input, { dx: 0.3 })
  await sleep(200)
  await me.type(`https://www.youtube.com/watch?v=${SONG}`, 60)
  await sleep(300)
  await me.click(page.getByRole('button', { name: /Make tab/ }))

  // 2. the progress, sped up
  chapter('the progress')
  await page.locator('ol li').first().waitFor()
  await sleep(200)
  await me.scroll(330, 900)
  speed(2.6)
  await page.getByRole('button', { name: /Open the sheet/ }).waitFor({ timeout: 60000 })
  speed(1)
  await sleep(900)

  // 3. the sheet: synth, video, fretboard, bars, engraved preview
  chapter('the sheet')
  await me.click(page.getByRole('button', { name: /Open the sheet/ }))
  await loading(page, speed)
  await sleep(1000)
  const tabsTop = () => page.locator('nav').last().evaluate((n) => n.getBoundingClientRect().top + scrollY - 12)
  await me.scroll(await tabsTop(), 1000)
  await me.to(page.locator('img[src*="preview/page-1"]').first(), { dx: 0.5, dy: 0.3 })
  await sleep(1200)

  // 4. edit the tab text: the preview follows
  chapter('edit the tab text')
  await me.click(page.getByRole('button', { name: 'Edit', exact: true }))
  await loading(page, speed)
  // (not on the `bar 5:` label: that plays the video from there)
  await me.click(page.locator('.cm-line').first(), { dx: 0.9 })
  await page.keyboard.press('Meta+ArrowUp')
  await sleep(250)
  await me.type('== Verse\n', 11)
  speed(3)
  await page.getByText('Rendering').waitFor({ timeout: 10000 }).catch(() => {})
  await page.getByText('Rendered').waitFor({ timeout: 20000 })
  speed(1)
  const sheet = page.locator('div.overflow-y-auto').filter({ has: page.locator('img[src*="preview/page-1"]') }).last()
  await me.to(sheet, { dx: 0.5, dy: 0.6 })
  await me.scroll(150, 900, sheet)
  await sleep(700)

  // 5. synth playback: the playing note in the editor, the fretboard
  chapter('synth playback')
  await me.click(page.getByRole('button', { name: 'Play', exact: true }).first())
  await me.to(page.getByText('Following the synth'), { dx: 0.5, dy: 0.5 })
  await sleep(4000)

  // 6. teleprompter, following the synth
  chapter('teleprompter')
  await page.keyboard.press('t')
  await page.getByRole('dialog', { name: 'Teleprompter' }).waitFor()
  await me.moveTo(VIEW.width * 0.82, VIEW.height * 0.85, 700)
  await sleep(3800)
  await page.keyboard.press('Escape')
  await sleep(700)

  const end = await cast.stop()
  await context.close()
  return { frames: cast.frames, marks, chapters, end }
}

// ---------------------------------------------------------------- encoding

/** The frames with their (sped-up) durations, as an ffconcat list. */
function concatList({ frames, marks, chapters, end }, file) {
  // real time -> video time, `marks` giving the speed from each point on
  const remap = (t) => {
    let out = 0
    for (let i = 0; i < marks.length; i++) {
      const [from, k] = marks[i]
      const to = marks[i + 1]?.[0] ?? Infinity
      if (t <= from) break
      out += (Math.min(t, to) - from) / k
    }
    return out
  }
  const usable = frames.filter((f) => f.t >= marks[0][0] - 1)
  // the frame shown when the recording starts
  const lines = ['ffconcat version 1.0']
  let last = null
  for (let i = 0; i < usable.length; i++) {
    const a = remap(Math.max(usable[i].t, marks[0][0]))
    const b = remap(usable[i + 1]?.t ?? end)
    if (b - a <= 0) continue
    lines.push(`file '${usable[i].file}'`, `duration ${(b - a).toFixed(4)}`)
    last = usable[i].file
  }
  lines.push(`file '${last}'`) // the concat demuxer drops the last duration otherwise
  fs.writeFileSync(file, lines.join('\n') + '\n')
  for (const [t, name] of chapters) log(`  ${remap(t).toFixed(1).padStart(5)} s  ${name}`)
  return remap(end)
}

function encode(rec, name) {
  fs.mkdirSync(OUT, { recursive: true })
  const list = path.join(TMP, `${name}.txt`)
  const length = concatList(rec, list)
  log(`${name}: ${rec.frames.length} frames, ${length.toFixed(1)} s`)
  const mp4 = path.join(OUT, `${name}.mp4`)
  const webp = path.join(OUT, `${name}.webp`)
  const ff = ['-hide_banner', '-loglevel', 'error', '-y']
  run('ffmpeg', [...ff, '-f', 'concat', '-safe', '0', '-i', list,
    '-vf', 'fps=30,scale=1280:-2:flags=lanczos,format=yuv420p',
    '-c:v', 'libx264', '-preset', 'veryslow', '-crf', '27', '-tune', 'animation', '-movflags', '+faststart', '-an', mp4])
  run('ffmpeg', [...ff, '-i', mp4,
    '-vf', 'fps=12,scale=960:-2:flags=lanczos',
    '-c:v', 'libwebp_anim', '-lossless', '0', '-quality', '65', '-compression_level', '6', '-loop', '0', webp])
  for (const f of [mp4, webp]) log(`${path.relative(ROOT, f)}: ${(fs.statSync(f).size / 1e6).toFixed(2)} MB`)
}

// ---------------------------------------------------------------- main

let server
try {
  const uiDir = buildUi()
  const bin = binary()
  server = await startServer(bin)
  log(`server on http://localhost:${PORT}, work dir ${TMP}/work`)
  const browser = await chromium.launch({ args: ['--autoplay-policy=no-user-gesture-required', '--hide-scrollbars'] })
  try {
    for (const theme of THEMES) {
      // a fresh copy for each take (the edit is saved)
      if (theme !== THEMES[0]) {
        server.kill()
        fs.rmSync(path.join(TMP, 'work'), { recursive: true })
        server = await startServer(bin)
      }
      log(`recording (${theme})`)
      const rec = await record(browser, uiDir, theme)
      encode(rec, theme === 'dark' ? 'demo' : 'demo-light')
    }
  } finally {
    await browser.close()
  }
} finally {
  server?.kill()
  if (KEEP) log(`kept ${TMP}`)
  else fs.rmSync(TMP, { recursive: true, force: true })
}
