import { test, describe } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { buildUpdateManifest } from '../scripts/generate-update-manifest.mjs';
import { packageArtifacts } from '../scripts/package-artifacts.mjs';
import { describeUpdate } from '../src/config/scripts/updates.js';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'securo-update-'));

describe('Updater release pipeline', () => {
  test('signatures follow the renamed installers and end up in latest.json', () => {
    const bundles = tmp();
    const outDir = path.join(tmp(), 'artifacts');
    fs.mkdirSync(path.join(bundles, 'nsis'));
    fs.mkdirSync(path.join(bundles, 'msi'));
    fs.writeFileSync(path.join(bundles, 'nsis', 'Securo_1.2.3_x64-setup.exe'), 'exe');
    fs.writeFileSync(path.join(bundles, 'nsis', 'Securo_1.2.3_x64-setup.exe.sig'), 'sig-exe\n');
    fs.writeFileSync(path.join(bundles, 'msi', 'Securo_1.2.3_x64_en-US.msi'), 'msi');
    fs.writeFileSync(path.join(bundles, 'msi', 'Securo_1.2.3_x64_en-US.msi.sig'), 'sig-msi\n');

    packageArtifacts({ apkSearchDir: path.join(bundles, 'none'), bundleSearchDirs: [bundles], outDir, versionOverride: '1.2.3' });
    const tag = fs.readdirSync(outDir).find((f) => f.endsWith('-setup.exe')).split('-')[1];
    const manifest = buildUpdateManifest({ assetsDir: outDir, tag, notes: 'n' });

    assert.equal(manifest.version, tag.slice(1));
    assert.equal(manifest.platforms['windows-x86_64-nsis'].signature, 'sig-exe');
    assert.equal(manifest.platforms['windows-x86_64-msi'].signature, 'sig-msi');
    assert.deepEqual(manifest.platforms['windows-x86_64'], manifest.platforms['windows-x86_64-nsis']);
    assert.ok(manifest.platforms['windows-x86_64-msi'].url.endsWith(`/${tag}/securo-${tag}-windows-x64.msi`));
  });

  test('refuses to publish a manifest when a signature is missing', () => {
    const dir = tmp();
    fs.writeFileSync(path.join(dir, 'securo-v1.2.3-windows-x64-setup.exe'), 'exe');
    assert.throws(() => buildUpdateManifest({ assetsDir: dir, tag: 'v1.2.3' }), /Missing signed asset/);
  });

  test('rejects non-version tags', () => {
    assert.throws(() => buildUpdateManifest({ assetsDir: tmp(), tag: 'manual-12' }), /version tag/);
  });

  test('config screen offers install only when a newer version exists', () => {
    const copy = { installUpdate: 'Install {version}', upToDate: 'Latest ({currentVersion})' };
    assert.equal(describeUpdate({ version: '1.2.3', currentVersion: '1.0.0' }, copy).action, 'Install 1.2.3');
    const current = describeUpdate({ version: null, currentVersion: '1.2.3' }, copy);
    assert.equal(current.installable, false);
    assert.equal(current.message, 'Latest (1.2.3)');
  });
});
