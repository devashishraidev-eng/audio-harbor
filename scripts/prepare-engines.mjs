#!/usr/bin/env node
/**
 * Verify pinned SHA-256 hashes for the static ffmpeg/ffprobe binaries and
 * copy them into src-tauri/binaries with Tauri's required -$TARGET_TRIPLE
 * suffix. A tampered binary fails the build before it can be bundled.
 *
 * ffmpeg-static downloads the binary for the current platform during
 * npm install; @ffprobe-installer/ffprobe ships platform packages.
 */
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { chmod, copyFile, mkdir, readFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import ffmpegPath from 'ffmpeg-static'
import ffprobe from '@ffprobe-installer/ffprobe'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const triple =
  process.argv[2] ??
  execFileSync('rustc', ['--print', 'host-tuple'], { encoding: 'utf8' }).trim()
const exe = triple.includes('windows') ? '.exe' : ''
const out = path.join(root, 'src-tauri', 'binaries')

if (!ffmpegPath || !ffprobe?.path) {
  throw new Error('ffmpeg/ffprobe packages are missing; run npm install first')
}

const checksums = JSON.parse(
  await readFile(path.join(root, 'scripts', 'engine-checksums.json'), 'utf8'),
)
const expected = checksums[triple]
if (!expected) {
  throw new Error(
    `No pinned engine checksums for ${triple}. Add them to scripts/engine-checksums.json before packaging.`,
  )
}

async function sha256(file) {
  const hash = createHash('sha256')
  for await (const chunk of createReadStream(file)) hash.update(chunk)
  return hash.digest('hex')
}

await mkdir(out, { recursive: true })

for (const [name, source] of [
  ['ffmpeg', ffmpegPath],
  ['ffprobe', ffprobe.path],
]) {
  const actual = await sha256(source)
  if (actual !== expected[name]) {
    throw new Error(
      `Checksum mismatch for ${name} (${expected.platform}, ${triple}): expected ${expected[name]}, got ${actual}. Refusing to bundle an unverified binary.`,
    )
  }
  const target = path.join(out, `${name}-${triple}${exe}`)
  await copyFile(source, target)
  if (!triple.includes('windows')) await chmod(target, 0o755)
  console.log(`verified sha256 ${actual.slice(0, 12)}… and bundled ${path.relative(root, target)}`)
}
