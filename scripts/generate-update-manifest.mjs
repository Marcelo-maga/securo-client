#!/usr/bin/env node
// Builds the `latest.json` manifest consumed by the desktop updater from the signed release assets.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const REPOSITORY = 'Marcelo-maga/securo-client';

// The updater looks up `{os}-{arch}-{installer}` first, so MSI installs keep updating via MSI.
const WINDOWS_TARGETS = [
  { suffix: '-windows-x64-setup.exe', keys: ['windows-x86_64-nsis', 'windows-x86_64'] },
  { suffix: '-windows-x64.msi', keys: ['windows-x86_64-msi'] },
];

export function buildUpdateManifest({ assetsDir, tag, notes = '', pubDate = new Date().toISOString() }) {
  if (!/^v\d+\.\d+\.\d+/.test(tag || '')) {
    throw new Error(`Expected a version tag like v1.2.3, got "${tag}"`);
  }

  const platforms = {};
  for (const { suffix, keys } of WINDOWS_TARGETS) {
    const fileName = `securo-${tag}${suffix}`;
    const signaturePath = path.join(assetsDir, `${fileName}.sig`);
    if (!fs.existsSync(path.join(assetsDir, fileName)) || !fs.existsSync(signaturePath)) {
      throw new Error(`Missing signed asset: ${fileName} (and ${fileName}.sig)`);
    }
    const entry = {
      signature: fs.readFileSync(signaturePath, 'utf8').trim(),
      url: `https://github.com/${REPOSITORY}/releases/download/${tag}/${fileName}`,
    };
    for (const key of keys) platforms[key] = entry;
  }

  return { version: tag.slice(1), notes, pub_date: pubDate, platforms };
}

const isMain = process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1]);
if (isMain) {
  const [assetsDir, tag] = process.argv.slice(2);
  try {
    const manifest = buildUpdateManifest({ assetsDir, tag, notes: process.env.RELEASE_NOTES || '' });
    fs.writeFileSync(path.join(assetsDir, 'latest.json'), JSON.stringify(manifest, null, 2) + '\n');
    console.log(`latest.json written for ${tag}`);
  } catch (err) {
    console.error(`Error: ${err.message}`);
    process.exit(1);
  }
}
