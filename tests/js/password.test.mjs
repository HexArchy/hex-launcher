// The word about a new password. Run: npm test.
import test from 'node:test';
import assert from 'node:assert/strict';
import { strength } from '../../crates/hex-app/ui/js/password.js';

const of = (p) => strength(p, 8);

test('length counts, signs are not asked for', () => {
  assert.deepEqual(['', 'abc', 'kbtrxnmf', 'kX9#qpLz', 'зелёный чайник', 'correct horse battery'].map(of), ['', 'short', 'weak', 'weak', 'good', 'strong']);
  assert.equal(of('👾🎮🕹️🎲'), 'short');
});

test('what everybody tries first is easy to guess, whatever stands around it', () => {
  for (const p of ['password', 'Password123!', 'passwordpassword', 'p@ssword1', 'йцукен12345', 'Пароль2026', '12345678', '9876543210', 'aaaaaaaaaaaaaaaaaaaa', '1212121212121212', 'abcabcabcabcabcabc', '2026!!welcome', 'qwertyuiop', 'i love you']) assert.equal(of(p), 'known', p);
});

test('a common word within something of one\'s own does no harm', () => {
  assert.equal(of('monkey 8472 on the 9th roof'), 'strong');
  assert.equal(of('abc 84729173640021'), 'strong');
});
