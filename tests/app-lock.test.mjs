import { test, describe } from 'node:test';
import assert from 'node:assert/strict';
import { createAppLock, shouldRelock, RELOCK_AFTER_MS } from '../src-tauri/bridge/app-lock.js';
import { isClientMenuRoute } from '../src-tauri/bridge/client-menu.js';

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

function fakeWindow() {
  const listeners = {};
  const element = () => ({
    style: {},
    children: [],
    listeners: {},
    setAttribute() {},
    addEventListener(name, fn) { this.listeners[name] = fn; },
    append(...nodes) { this.children.push(...nodes); },
    appendChild(node) { this.children.push(node); node.parent = this; },
    querySelector() { return null; },
    remove() { this.parent.children = this.parent.children.filter((c) => c !== this); },
  });
  const document = {
    visibilityState: 'visible',
    body: element(),
    createElement: element,
    addEventListener(name, fn) { listeners[name] = fn; },
  };
  return { document, navigator: { language: 'en-US' }, listeners };
}

describe('Biometric app lock', () => {
  test('does not hold requests when the lock is off', async () => {
    const win = fakeWindow();
    const lock = createAppLock(win, async () => ({ enabled: false, locked: false }));
    await lock.whenUnlocked();
    assert.equal(win.document.body.children.length, 0);
  });

  test('holds requests until authentication succeeds', async () => {
    const win = fakeWindow();
    let allow = false;
    const lock = createAppLock(win, async (cmd) => {
      if (cmd === 'get_app_lock_status') return { enabled: true, locked: true };
      if (cmd === 'unlock_app' && !allow) throw new Error('cancelled');
    });
    let released = false;
    lock.whenUnlocked().then(() => { released = true; });
    await tick();
    assert.equal(released, false);
    assert.equal(win.document.body.children.length, 1);

    // Retry through the unlock button
    allow = true;
    const button = win.document.body.children[0].children.at(-1);
    await button.listeners.click();
    await tick();
    assert.equal(released, true);
    assert.equal(win.document.body.children.length, 0);
  });

  test('does not re-prompt in a loop after the user cancels', async () => {
    const win = fakeWindow();
    let prompts = 0;
    createAppLock(win, async (cmd) => {
      if (cmd === 'get_app_lock_status') return { enabled: true, locked: true };
      if (cmd === 'unlock_app') { prompts += 1; throw new Error('cancelled'); }
    });
    await tick();
    // The system prompt closing shows the page again
    win.listeners.visibilitychange();
    await tick();
    assert.equal(prompts, 1);
  });

  test('relocks only after the grace period in background', () => {
    assert.equal(shouldRelock(null, 10 ** 9), false);
    assert.equal(shouldRelock(1000, 1000 + RELOCK_AFTER_MS - 1), false);
    assert.equal(shouldRelock(1000, 1000 + RELOCK_AFTER_MS), true);
  });

  test('app settings button only appears on login and settings routes', () => {
    assert.equal(isClientMenuRoute('#/login'), true);
    assert.equal(isClientMenuRoute('#/workspace/settings'), true);
    assert.equal(isClientMenuRoute('#/'), false);
    assert.equal(isClientMenuRoute('#/transactions'), false);
  });
});
