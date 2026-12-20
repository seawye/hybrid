// The browser server sends Mojang's session checks only through the operator's relays, and
// only the server confirms a save.
//
//   node --test crates/hybrid-web/web/test/runtime.test.mjs

import assert from 'node:assert/strict';
import test from 'node:test';

import { confirmsSave, operatorApiRelay } from '../runtime.js';

test('only the operator relays answer session checks', () => {
  const production = 'https://tunnel.hybrid.local:25581/fetch?url=';
  assert.equal(operatorApiRelay(production, false), production);
  for (const other of [
    'https://eu1.relays.tunnel.hybrid.local:25581/fetch?url=',
    'https://evil.example:25581/fetch?url=',
    'https://tunnel.hybrid.local.evil.example:25581/fetch?url=',
    'http://tunnel.hybrid.local:25581/fetch?url=',
    'https://tunnel.hybrid.local:25581/other?url=',
    'https://user@evil.example/fetch?url=',
    'not a url',
  ]) {
    assert.equal(operatorApiRelay(other, false), '', other);
  }
  assert.equal(operatorApiRelay('', false), '');
  // A developer page (localhost) may use a local relay.
  assert.equal(operatorApiRelay('http://127.0.0.1:25581/fetch?url=', true), 'http://127.0.0.1:25581/fetch?url=');
});

test('only the server confirms a save', () => {
  assert.ok(confirmsSave('[12:00:01] [Server thread/INFO]: Saving the game\n[12:00:02] [Server thread/INFO]: Saved the game\n'));
  assert.ok(confirmsSave('[12:00:02] [Server thread/INFO]: Saved the game'));
  assert.ok(confirmsSave('[12:00:02] [Storage IO/INFO]: System chat: Saved the game\n'));
  assert.ok(!confirmsSave('[12:00:02] [Server thread/INFO]: <Alex> Saved the game\n'));
  assert.ok(!confirmsSave('[12:00:02] [Server thread/INFO]: <Alex> ]: Saved the game\n'));
  assert.ok(!confirmsSave('[12:00:02] [Server thread/INFO]: Saved the game, said Alex\n'));
  assert.ok(!confirmsSave('[12:00:02] [Server thread/INFO]: System chat: <Alex> Saved the game\n'));
});
