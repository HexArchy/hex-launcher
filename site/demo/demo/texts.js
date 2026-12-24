// Words of the launcher the demo says otherwise, in every language it speaks: the PIN a visitor has to know, the example computer that is judged,
// the phone that is drawn. Russian and English are changed in place; tools/build-site.ps1 adds the others to the files in js/lang/.
const PIN = ['pin.parent', 'pin.enter', 'pin.old'];
const OWN = {
  en: ['(1234 in this demo)', { 'fit.title': 'Will it run here (an example computer)', 'fit.titleMac': 'Will it run here (an example computer)', 'fit.pc': 'the example computer', 'fit.pcMac': 'the example Mac', 'phone.offHint': 'In this demo a phone is drawn next to the screen: swipe on it' }],
  ru: ['(в этом демо 1234)', { 'fit.title': 'Пойдёт ли здесь (компьютер для примера)', 'fit.titleMac': 'Пойдёт ли здесь (компьютер для примера)', 'fit.pc': 'на компьютере из примера', 'fit.pcMac': 'на Mac из примера', 'phone.offHint': 'В этом демо телефон нарисован рядом с экраном: водите по нему пальцем или мышью' }],
  de: ['(in dieser Demo 1234)', { 'fit.title': 'Läuft es (Beispiel-PC)', 'fit.titleMac': 'Läuft es (Beispiel-Mac)', 'fit.pc': 'dem Beispiel-PC', 'fit.pcMac': 'dem Beispiel-Mac', 'phone.offHint': 'In dieser Demo ist ein Handy neben dem Bildschirm gezeichnet: Wische darauf' }],
  es: ['(1234 en esta demo)', { 'fit.title': '¿Funcionará? (PC de ejemplo)', 'fit.titleMac': '¿Funcionará? (Mac de ejemplo)', 'fit.pc': 'el PC de ejemplo', 'fit.pcMac': 'el Mac de ejemplo', 'phone.offHint': 'En esta demo hay un teléfono dibujado junto a la pantalla: desliza el dedo por él' }],
  fr: ['(1234 dans cette démo)', { 'fit.title': 'Compatibilité (PC d’exemple)', 'fit.titleMac': 'Compatibilité (Mac d’exemple)', 'fit.pc': 'le PC d’exemple', 'fit.pcMac': 'le Mac d’exemple', 'phone.offHint': 'Dans cette démo, un téléphone est dessiné à côté de l’écran : faites glisser le doigt dessus' }],
  'pt-BR': ['(1234 nesta demo)', { 'fit.title': 'Roda? (PC de exemplo)', 'fit.titleMac': 'Roda? (Mac de exemplo)', 'fit.pc': 'o PC de exemplo', 'fit.pcMac': 'o Mac de exemplo', 'phone.offHint': 'Nesta demo, um celular aparece desenhado ao lado da tela: deslize nele' }],
  pl: ['(w tym demo 1234)', { 'fit.title': 'Czy pójdzie (przykładowy PC)', 'fit.titleMac': 'Czy pójdzie (przykładowy Mac)', 'fit.pc': 'na przykładowym PC', 'fit.pcMac': 'na przykładowym Macu', 'phone.offHint': 'W tym demo telefon jest narysowany obok ekranu: przesuwaj po nim palcem lub myszą' }],
  tr: ['(bu demoda 1234)', { 'fit.title': 'Çalışır mı (örnek bilgisayar)', 'fit.titleMac': 'Çalışır mı (örnek Mac)', 'fit.pc': 'örnek bilgisayarda', 'fit.pcMac': 'örnek Mac\'te', 'phone.offHint': 'Bu demoda telefon ekranın yanında çizili: üzerinde kaydır' }],
  uk: ['(у цьому демо 1234)', { 'fit.title': 'Чи піде (ПК для прикладу)', 'fit.titleMac': 'Чи піде (Mac для прикладу)', 'fit.pc': 'на ПК із прикладу', 'fit.pcMac': 'на Mac із прикладу', 'phone.offHint': 'У цьому демо телефон намальовано поруч з екраном: проведіть по ньому пальцем або мишею' }],
  'zh-CN': ['（此演示中为 1234）', { 'fit.title': '能否运行（示例电脑）', 'fit.titleMac': '能否运行（示例 Mac）', 'fit.pc': '示例电脑', 'fit.pcMac': '示例 Mac', 'phone.offHint': '此演示在屏幕旁边画了一部手机：在上面滑动即可' }],
  ja: ['（このデモでは1234）', { 'fit.title': '動作するか（例のPC）', 'fit.titleMac': '動作するか（例のMac）', 'fit.pc': '例のPC', 'fit.pcMac': '例のMac', 'phone.offHint': 'このデモでは画面の横にスマートフォンが描かれています。その上でスワイプしてください' }],
  ko: ['(이 데모에서는 1234)', { 'fit.title': '실행 가능 여부 (예시 PC)', 'fit.titleMac': '실행 가능 여부 (예시 Mac)', 'fit.pc': '예시 PC', 'fit.pcMac': '예시 Mac', 'phone.offHint': '이 데모에서는 화면 옆에 휴대폰이 그려져 있습니다. 그 위에서 밀어 보세요' }],
};
/** Changes the words in `texts`, the dictionary of the language `id`. */
export function demoTexts(texts, id) {
  for (const k of PIN) texts[k] += ' ' + OWN[id][0];
  Object.assign(texts, OWN[id][1]);
}
