import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';

const read = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));

// Android has a single activity: a second window is drawn over the first one, which
// would always show the configuration screen and ignore auto-connect.
test('Android creates only the main window, starting at the bootstrap page', () => {
  const { windows } = read('src-tauri/tauri.android.conf.json').app;
  assert.deepEqual(windows.map((w) => w.label), ['main']);
  const desktopMain = read('src-tauri/tauri.conf.json').app.windows.find((w) => w.label === 'main');
  assert.equal(windows[0].url, desktopMain.url);
});
