#!/usr/bin/env node
/** Add the experimental/test badge label to all frontend AI locales. */
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const localesDir = join(root, 'src', 'shared', 'locales')
const translations = {
  'en-US': 'Test',
  'zh-CN': '测试',
  'zh-TW': '測試',
  ja: 'テスト',
  ko: '테스트',
  fr: 'Test',
  es: 'Prueba',
  de: 'Test',
  it: 'Test',
  'pt-BR': 'Teste',
  ru: 'Тест',
  nl: 'Test',
  pl: 'Test',
  uk: 'Тест',
  tr: 'Test',
  id: 'Uji',
  vi: 'Thử nghiệm',
  th: 'ทดสอบ',
  hi: 'परीक्षण',
  ar: 'اختبار',
  fa: 'آزمایشی',
  bg: 'Тест',
  ca: 'Prova',
  el: 'Δοκιμή',
  hu: 'Teszt',
  nb: 'Test',
  ro: 'Test',
}

let updated = 0
for (const entry of readdirSync(localesDir, { withFileTypes: true })) {
  if (!entry.isDirectory()) continue
  const path = join(localesDir, entry.name, 'messages.json')
  const messages = JSON.parse(readFileSync(path, 'utf8'))
  messages.ai ??= {}
  messages.ai.test = translations[entry.name] ?? 'Test'
  writeFileSync(path, `${JSON.stringify(messages, null, 2)}\n`)
  updated += 1
}
console.log(`Updated ${updated} locales with the AI test badge label.`)
