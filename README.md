# AudioHarbor

Paste a link, get a 320 kbps stereo 44.1 kHz MP3 or the highest-quality video.
A local-first desktop app built with **Tauri 2 + TanStack Start (SPA mode)** on
the frontend and **Rust + yt-dlp + ffmpeg** underneath.

**Public downloads:** https://deva92dev.github.io/audio-harbor-downloads/

## What it does

1. Paste a media link.
2. Probe it with yt-dlp and see the title, source, duration, audio format,
   available video heights/container, subtitle language, and estimated size.
3. Choose **Audio downloader** or **Video downloader** at the top.
   - Audio: yt-dlp downloads the best source audio, then Rust runs ffmpeg with
     `libmp3lame -b:a 320k -ac 2 -ar 44100`, so every result — even an
     already-MP3 source — is **MP3 320 kbps, stereo, 44.1 kHz**.
   - Video: choose 2160p, 1440p, 1080p, or 720p when available. yt-dlp
     downloads `bestvideo+bestaudio` at that tier and ffmpeg merges without
     re-encoding. Available subtitles are saved as `.srt` files.
4. Choose the destination folder in the native picker, then save with live
   progress, cancel, and a local history.

## Free downloads

Each install includes **5 successful downloads for its lifetime** — not 5 per
day, and no reset after a restart. Only a completed download counts; failed,
cancelled, or probed links do not. Audio and video downloads share the same
allowance. The count lives in `usage.json` and a mirrored `usage.backup.json`;
the app keeps the higher value, so deleting or editing one file does not reset
the allowance. The UI shows “N of 5 free downloads left”. The 0.1.5 build
displays the count only; paid passes and the hard block arrive in 0.2.0, so the
zero state says passes are coming rather than claiming downloads are blocked.

Public builds hide Settings; download destination is chosen per download.

## Requirements

- Linux x86_64 (developed on Omarchy/Arch), Rust 1.84+, Node 20+
- WebKitGTK 4.1, GTK3, libsoup3 (Tauri Linux prerequisites)
- `yt-dlp`, `ffmpeg`, and `ffprobe` — all bundled as sidecars; no separate
  install is required. `ffmpeg-static` supplies the encoder and
  `@ffprobe-installer/ffprobe` supplies ffprobe.

## Run

```bash
npm install
node scripts/fetch-engines.mjs   # checksum-verified yt-dlp for this host
npm run desktop
```

`npm run desktop` starts Vite and then Tauri. The browser-only preview (`npm
run dev`) shows the UI but cannot download.

## Build

```bash
node scripts/fetch-engines.mjs
npm run tauri build
```

Artifacts land in `src-tauri/target/release/bundle/`:

| OS | Outputs |
|---|---|
| Linux | AppImage, `.deb` |
| macOS | `.app`, `.dmg` (Apple Silicon; universal is optional) |
| Windows | `.msi`, NSIS `.exe` |

macOS and Windows cannot be cross-compiled reliably from Linux. They build on
native CI runners; `.github/workflows/release.yml` runs the three-platform
matrix on a version tag. macOS signing/notarization turns on when the Apple
secrets are present.

## Bundled engines

Tauri expects one binary per target triple. `npm run prepare:engines` copies
the static `ffmpeg`/`ffprobe` for the host into `src-tauri/binaries`, and
`scripts/fetch-engines.mjs` fetches yt-dlp:

```
src-tauri/binaries/yt-dlp-<triple>[.exe]
src-tauri/binaries/ffmpeg-<triple>[.exe]
src-tauri/binaries/ffprobe-<triple>[.exe]
```

`scripts/fetch-engines.mjs` downloads the official yt-dlp release for a triple
and verifies its SHA-256 against `SHA2-256SUMS`. The binaries are gitignored
because they are build inputs, not source. At runtime the app looks for the
bundled binaries next to its executable first, then falls back to `PATH` and
Homebrew locations.

## Architecture

```
src/
├── routes/                 route shell (TanStack Start SPA)
├── app/                    composition root + home feature wiring
├── features/               micro-frontend modules, one public API each
│   ├── engine/             engine status
│   ├── probe/              paste + probe
│   ├── downloads/          active tasks + progress
│   ├── library/            saved history
│   └── settings/           lazy-loaded settings feature
└── shared/                 UI primitives, IPC, types, formatting

src-tauri/src/
├── commands.rs             thin validated IPC entrypoints
├── services/               engines, probe, download, reveal
├── repository.rs           atomic JSON persistence
├── models.rs               DTOs shared with the frontend
├── state.rs                app state + concurrency
└── error.rs                structured errors
```

Feature rules:

- A feature exposes one public API via its `index.ts`.
- Features do not import each other. The composition root (`src/app`) wires them.
- Shared primitives live in `src/shared` and know nothing about features.
- Settings is lazy-loaded as an independent chunk.

## Performance model

- Download progress streams over a Tauri **Channel** (the documented fast path);
  the global event system is used only for the terminal `download://finished`
  message.
- Task state lives in a typed `useReducer`, so an update replaces only the
  affected task object. `TaskRow` and `HistoryItem` are memoized, so one
  progress tick re-renders one row.
- Progress is coalesced in Rust (250 ms) and yt-dlp emits at 0.5 s intervals.
- Downloads use chunked range requests (`--http-chunk-size 10M`), four
  parallel fragments, and retries; combined-only formats prefer the smallest
  video carrying the audio.
- Probe responses are normalized to a small DTO instead of shipping yt-dlp's
  full format list across IPC.
- Settings is a lazy chunk; the main route stays small.
- Release Rust profile uses `lto`, `codegen-units = 1`, `opt-level = 3`,
  `panic = "abort"`, and stripped symbols.

Measured 0.1.7 public artifacts (engines bundled, so users install nothing):

| Platform | Artifact | Size |
|---|---|---|
| macOS Apple Silicon | `.dmg` (ad-hoc signed) | 72.1 MB |
| Windows x64 | NSIS `.exe` / `.msi` | 68.8 / 85.4 MB |
| Linux x64 | `.AppImage` / `.deb` / `.rpm` | 177.3 / 105.0 / 105.0 MB |

The 10 MB project target is intentionally exceeded: the app ships `ffmpeg`,
`ffprobe`, and `yt-dlp` so no user has to install anything. Client JS remains
~120 KB gzip.

## Security


- The WebView gets only `core:default`; no shell or filesystem permission.
- yt-dlp is spawned from Rust with structured args (no shell string).
- URLs must be public `http(s)`; literal loopback/private hosts are rejected
  (DNS and redirect bypasses are tracked as SEC-01).
- Output paths are canonicalized and must stay inside the download folder.
- yt-dlp downloads are checksum-verified. ffmpeg/ffprobe provenance and the
  PATH fallback are still open items (SEC-08 and SEC-14).

## Rights

Use this for audio and video you have the right to keep. It does not bypass DRM
or paid access. Public posts only; login-gated Instagram/Twitter content is not
supported.

## License

AudioHarbor source code is released under the MIT License. Bundled third-party
components (ffmpeg, ffprobe, yt-dlp) remain under their own licenses.
