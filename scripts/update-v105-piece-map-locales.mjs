#!/usr/bin/env node
/** Adds the v1.0.5 collapsible piece-map copy to every locale file. */
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const localesRoot = join(root, 'src', 'shared', 'locales')

const english = {
  'task.piece-map': 'Piece map',
  'task.piece-map-show': 'Expand',
  'task.piece-map-hide': 'Collapse',
  'task.piece-map-empty': 'No piece data',
  'task.piece-map-count': '{count} pieces',
}

const translations = {
  'zh-CN': {
    'task.piece-map': '分片分布',
    'task.piece-map-show': '展开',
    'task.piece-map-hide': '收起',
    'task.piece-map-empty': '暂无分片数据',
    'task.piece-map-count': '{count} 个分片',
  },
  'zh-TW': {
    'task.piece-map': '分片分佈',
    'task.piece-map-show': '展開',
    'task.piece-map-hide': '收起',
    'task.piece-map-empty': '暫無分片資料',
    'task.piece-map-count': '{count} 個分片',
  },
}

function setPath(target, dottedKey, value) {
  const parts = dottedKey.split('.')
  let cursor = target
  for (const part of parts.slice(0, -1)) {
    cursor[part] ??= {}
    cursor = cursor[part]
  }
  cursor[parts.at(-1)] = value
}

for (const locale of readdirSync(localesRoot)) {
  const directory = join(localesRoot, locale)
  if (!statSync(directory).isDirectory()) continue
  const messagesPath = join(directory, 'messages.json')
  const messages = JSON.parse(readFileSync(messagesPath, 'utf8'))
  const copy = { ...english, ...(translations[locale] ?? {}) }
  for (const [key, value] of Object.entries(copy)) setPath(messages, key, value)
  writeFileSync(messagesPath, `${JSON.stringify(messages, null, 2)}\n`)
}

console.log('Added v1.0.5 piece-map UI copy to every locale.')
