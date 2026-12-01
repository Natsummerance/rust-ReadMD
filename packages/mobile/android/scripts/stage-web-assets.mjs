#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const source = fileURLToPath(new URL('../../../../assets/', import.meta.url));
const destination = process.argv[2];
if (!destination || !path.isAbsolute(destination)) throw Error('Pass an absolute staging assets directory');
if (path.resolve(destination).startsWith(path.resolve(source) + path.sep)) throw Error('Staging must be outside source assets');
let files = 0;
function copy(from, to) {
  const stat = fs.lstatSync(from);
  if (stat.isSymbolicLink()) throw Error(`Symlink assets are not packaged: ${path.relative(source, from)}`);
  if (stat.isDirectory()) {
    fs.mkdirSync(to, { recursive: true });
    for (const name of fs.readdirSync(from).sort()) copy(path.join(from, name), path.join(to, name));
  } else if (stat.isFile()) {
    fs.copyFileSync(from, to);
    files++;
  } else throw Error('Only regular web asset files are supported');
}
if (!fs.existsSync(path.join(source, 'index.html'))) throw Error('Shared assets/index.html is missing');
copy(source, path.join(destination, 'web'));
copy(fileURLToPath(new URL('../web/export-bridge.js', import.meta.url)), path.join(destination, 'readmd-export-bridge.js'));
console.log(`Staged ${files} shared web asset files`);
