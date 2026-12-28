#!/usr/bin/env node
/**
 * Packages a self-contained Windows portable ZIP archive for Rayload:
 *   Rayload-<version>-windows-<arch>-portable.zip
 *
 * Includes the release binary, aria2-next sidecar, bundled resources, and a
 * `portable` marker file so Rayload stores its data alongside the executable.
 */
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { basename, dirname, resolve } from 'node:path'

function parseArgs(argv) {
  const args = {}
  for (let i = 0; i < argv.length; i += 1) {
    const key = argv[i]
    if (key.startsWith('--') && i + 1 < argv.length) {
      args[key.slice(2)] = argv[i + 1]
      i += 1
    }
  }
  return args
}

const args = parseArgs(process.argv.slice(2))
const root = resolve(import.meta.dirname, '..')
const pkg = JSON.parse(readFileSync(resolve(root, 'package.json'), 'utf8'))
const version = args.version || pkg.version
const arch = args.arch || 'x86_64'
const target = args.target || (arch === 'arm64' ? 'aarch64-pc-windows-msvc' : 'x86_64-pc-windows-msvc')
const outDir = resolve(root, args.outDir || 'dist-windows')

const releaseDir = resolve(root, 'src-tauri', 'target', target, 'release')
const exeCandidates = [resolve(releaseDir, 'rayload.exe'), resolve(releaseDir, 'rayburst.exe')]
const appExe = exeCandidates.find((p) => existsSync(p))
if (!appExe) {
  throw new Error(`Release executable not found under ${releaseDir}`)
}

const tauriDir = resolve(root, 'src-tauri')
const { bundle } = JSON.parse(readFileSync(resolve(tauriDir, 'tauri.conf.json'), 'utf8'))

const folderName = `Rayload-${version}-windows-${arch}-portable`
mkdirSync(outDir, { recursive: true })
const stageDir = mkdtempSync(resolve(outDir, 'stage-'))

copyFileSync(appExe, resolve(stageDir, 'Rayload.exe'))
for (const binary of bundle.externalBin) {
  copyFileSync(resolve(tauriDir, `${binary}-${target}.exe`), resolve(stageDir, `${basename(binary)}.exe`))
}
for (const resource of bundle.resources) {
  const dest = resolve(stageDir, resource)
  mkdirSync(dirname(dest), { recursive: true })
  copyFileSync(resolve(tauriDir, resource), dest)
}

// Marker file enables Rayload portable mode (<exe_dir>/data).
writeFileSync(
  resolve(stageDir, 'portable'),
  'Rayload portable mode marker. Delete this file to store data in %APPDATA%.\n',
)

const zipPath = resolve(outDir, `${folderName}.zip`)
execFileSync(
  'powershell',
  [
    '-NoProfile',
    '-Command',
    'Compress-Archive -Path (Join-Path $env:STAGE_DIR "*") -DestinationPath $env:ZIP_PATH -Force',
  ],
  { stdio: 'inherit', env: { ...process.env, STAGE_DIR: stageDir, ZIP_PATH: zipPath } },
)
rmSync(stageDir, { recursive: true })

const sha256 = createHash('sha256').update(readFileSync(zipPath)).digest('hex')
writeFileSync(`${zipPath}.sha256`, `${sha256}  ${folderName}.zip\n`)
console.log(`Created ${zipPath} (${sha256})`)
