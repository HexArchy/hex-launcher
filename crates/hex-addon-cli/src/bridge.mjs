// Between `hex-addon test` and the sandbox: every line that comes in is a message of Hex, every line that goes out one of the add-on.
import fs from 'node:fs';
import { createInterface } from 'node:readline';
import { startFrame } from './runtime.mjs';

const { send } = startFrame(fs.readFileSync(new URL('./frame.js', import.meta.url), 'utf8'), (m) => process.stdout.write(JSON.stringify(m) + '\n'));
createInterface({ input: process.stdin }).on('line', (l) => send(JSON.parse(l))).on('close', () => process.exit(0));
