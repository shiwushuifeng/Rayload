#!/usr/bin/env node
/** Add the Web Transfer navigation hint to all frontend locales. */
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const localesDir = join(root, 'src', 'shared', 'locales')
const english = 'Transfer files between this device and a browser on the same network'
const translations = {
  'zh-CN': '在局域网内与浏览器互传文件',
  'zh-TW': '透過區域網路與瀏覽器互傳檔案',
}

let updated = 0
for (const entry of readdirSync(localesDir, { withFileTypes: true })) {
  if (!entry.isDirectory()) continue
  const path = join(localesDir, entry.name, 'messages.json')
  const messages = JSON.parse(readFileSync(path, 'utf8'))
  messages.onboarding ??= {}
  messages.onboarding['nav-hint-web-transfer'] = translations[entry.name] ?? english
  writeFileSync(path, `${JSON.stringify(messages, null, 2)}\n`)
  updated += 1
}
console.log(`Updated ${updated} locales with the Web Transfer navigation hint.`)
