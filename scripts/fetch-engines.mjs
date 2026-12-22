#!/usr/bin/env node
/**
 * Fetch the standalone yt-dlp sidecar for a target triple and verify its
 * SHA-256 against the release checksums before writing it into src-tauri.
 *
 * Usage:
 *   node scripts/fetch-engines.mjs                 # current host triple
 *   node scripts/fetch-engines.mjs <rust-triple>   # e.g. x86_64-pc-windows-msvc
 */
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { chmod, mkdir, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const binaries = path.join(root, 'src-tauri', 'binaries')
const base = 'https://github.com/yt-dlp/yt-dlp/releases/latest/download'

const hostTriple = execFileSync('rustc', ['--print', 'host-tuple'], {
  encoding: 'utf8',
}).trim()
const target = process.argv[2] ?? hostTriple

function assetFor(triple) {
  if (triple.includes('windows')) return { asset: 'yt-dlp.exe', exe: '.exe' }
  if (triple.includes('apple-darwin')) return { asset: 'yt-dlp_macos', exe: '' }
  if (triple.includes('aarch64')) return { asset: 'yt-dlp_linux_aarch64', exe: '' }
  return { asset: 'yt-dlp_linux', exe: '' }
}

function expectedChecksum(text, asset) {
  for (const line of text.split('\n')) {
    const [hash, name] = line.trim().split(/\s+/)
    if (name?.replace(/^\*/, '') === asset) return hash
  }
  return undefined
}

const { asset, exe } = assetFor(target)
const output = path.join(binaries, `yt-dlp-${target}${exe}`)
await mkdir(binaries, { recursive: true })

const sumsResponse = await fetch(`${base}/SHA2-256SUMS`)
if (!sumsResponse.ok) throw new Error(`checksums: HTTP ${sumsResponse.status}`)
const expected = expectedChecksum(await sumsResponse.text(), asset)
if (!expected) throw new Error(`no checksum listed for ${asset}`)

const response = await fetch(`${base}/${asset}`)
if (!response.ok) throw new Error(`${asset}: HTTP ${response.status}`)
const buffer = Buffer.from(await response.arrayBuffer())
const actual = createHash('sha256').update(buffer).digest('hex')
if (actual !== expected) {
  throw new Error(`checksum mismatch for ${asset}: ${actual} != ${expected}`)
}

await writeFile(output, buffer)
if (process.platform !== 'win32') await chmod(output, 0o755)
console.log(
  `wrote ${path.relative(root, output)} (${(buffer.length / 1e6).toFixed(1)} MB, sha256 ${actual.slice(0, 12)}…)`,
)
