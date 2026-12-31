#!/usr/bin/env node
// Stages the built site twice: at the root, as scuttle.aclt.dev serves it, and
// under /scuttle/, as GitHub Pages does until the domain is connected. `base`
// is relative so it should not matter, and this is how to see that it does not.

import { cpSync, mkdirSync, rmSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const www = join(dirname(fileURLToPath(import.meta.url)), '..');
const staged = join(www, '.preview/scuttle');

rmSync(join(www, '.preview'), { recursive: true, force: true });
mkdirSync(staged, { recursive: true });
cpSync(join(www, 'dist'), join(www, '.preview'), { recursive: true });
cpSync(join(www, 'dist'), staged, { recursive: true });

console.log('Staged. Open http://localhost:4173/ and http://localhost:4173/scuttle/');
