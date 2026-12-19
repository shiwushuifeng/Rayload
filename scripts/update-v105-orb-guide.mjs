import { readFileSync, writeFileSync } from 'node:fs'
const labels = {
  ar: 'تفعيل الفقاعة العائمة|ليس الآن',
  bg: 'Включване на плаващия бутон|Не сега',
  ca: 'Activa la bombolla flotant|Ara no',
  de: 'Schwebende Kugel aktivieren|Jetzt nicht',
  el: 'Ενεργοποίηση αιωρούμενης σφαίρας|Όχι τώρα',
  'en-US': 'Enable floating orb|Not now',
  es: 'Activar burbuja flotante|Ahora no',
  fa: 'فعال‌سازی حباب شناور|فعلاً نه',
  fr: 'Activer la bulle flottante|Pas maintenant',
  hi: 'फ़्लोटिंग बबल चालू करें|अभी नहीं',
  hu: 'Lebegő gomb bekapcsolása|Most nem',
  id: 'Aktifkan bola mengambang|Nanti',
  it: 'Attiva sfera mobile|Non ora',
  ja: 'フローティングボールを有効化|今はしない',
  ko: '플로팅 볼 켜기|나중에',
  nb: 'Aktiver flytende kule|Ikke nå',
  nl: 'Zwevende bol inschakelen|Nu niet',
  pl: 'Włącz pływającą kulę|Nie teraz',
  'pt-BR': 'Ativar bolha flutuante|Agora não',
  ro: 'Activează bula plutitoare|Nu acum',
  ru: 'Включить плавающий шар|Не сейчас',
  th: 'เปิดลูกบอลลอย|ไว้ภายหลัง',
  tr: 'Yüzen topu etkinleştir|Şimdi değil',
  uk: 'Увімкнути рухому кульку|Не зараз',
  vi: 'Bật bóng nổi|Để sau',
  'zh-CN': '开启悬浮球|暂不开启',
  'zh-TW': '開啟懸浮球|暫不開啟',
}
for (const [locale, text] of Object.entries(labels)) {
  const file = new URL('../src/shared/locales/' + locale + '/messages.json', import.meta.url)
  const data = JSON.parse(readFileSync(file, 'utf8'))
  const [enable, later] = text.split('|')
  data.preferences['orb-enable'] = enable
  data.preferences['orb-later'] = later
  writeFileSync(file, JSON.stringify(data, null, 2) + '\n')
}
