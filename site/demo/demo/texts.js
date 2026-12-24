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
};
/** Changes the words in `texts`, the dictionary of the language `id`. */
export function demoTexts(texts, id) {
  for (const k of PIN) texts[k] += ' ' + OWN[id][0];
  Object.assign(texts, OWN[id][1]);
}
