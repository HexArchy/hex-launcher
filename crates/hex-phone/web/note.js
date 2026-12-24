// The user's note of a game, written on the phone. The PC decides: when its text changed meanwhile, that one is shown, and what was typed here
// can be put back by hand.
import { send } from './link.js';
import { button, closeSheet, cross, el, isSheet, openSheet, toast } from './page.js';
import { t } from './texts.js';

const MAX = 1000;
/** What was typed when the connection or the profile took the page away. Only in memory. */
const drafts = new Map();
let open = 0;

/** Somebody is writing: the page must not be taken away because the Wi-Fi is. */
export const isWriting = () => open !== 0 && isSheet(open);

/** Plain text: no tabs, no control characters; the PC would refuse them. */
export const clean = (s) => s.replace(/\r\n?/g, '\n').replace(/[\u0000-\u0009\u000b-\u001f\u007f-\u009f]/g, ' ').trim();

/** `note`: the text the page knows. `done(text)`: it was saved. */
export function editNote(game, note, done) {
  let { was, text } = drafts.get(game.id) || { was: note, text: note };
  const area = el('textarea');
  area.rows = 6;
  area.maxLength = MAX;
  area.value = text;
  area.placeholder = t('noteHint');
  area.setAttribute('aria-label', t('note'));
  const says = el('p');
  says.setAttribute('role', 'status');
  let mine = '';
  const back = button('plain', 'noteMine', () => {
    area.value = mine;
    says.textContent = '';
    back.hidden = true;
    keep();
    area.focus();
  });
  back.hidden = true;
  const keep = () => (area.value === was ? drafts.delete(game.id) : drafts.set(game.id, { was, text: area.value }));
  area.addEventListener('input', keep);

  const save = button('main', 'save', async () => {
    text = clean(area.value);
    if (text === was) {
      drafts.delete(game.id);
      return closeSheet();
    }
    save.classList.add('busy');
    const r = await send({ c: 'note', id: game.id, v: text, was }).catch(() => ({ e: 'off' }));
    save.classList.remove('busy');
    if (r.ok) {
      drafts.delete(game.id);
      if (isSheet(me)) closeSheet();
      toast(t(r.note ? 'noteSaved' : 'noteGone'));
      return done(r.note);
    }
    if (!isSheet(me)) return;
    if (r.e === 'changed') {
      mine = text;
      area.value = was = r.note;
      back.hidden = false;
      done(r.note);
    }
    says.textContent = t(r.e === 'changed' ? 'noteChanged' : r.e === 'off' ? 'noteOff' : 'no.' + (r.e === 'bad' ? 'failed' : r.e));
  });
  const x = cross();
  x.addEventListener('click', () => drafts.delete(game.id));
  const top = el('div', 'top');
  top.append(x, save);
  const me = (open = openSheet([top, el('small', '', game.title), area, says, back], t('note'), 'full'));
  area.setSelectionRange(area.value.length, area.value.length);
}

/** The line that shows a note and opens it. */
export function paintNote(b, note) {
  if (note) b.replaceChildren(el('small', '', t('note')), note);
  else b.textContent = t('addNote');
  b.classList.toggle('none', !note);
  b.setAttribute('aria-label', note ? t('note') + ': ' + note : t('addNote'));
}
