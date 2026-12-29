'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { Decoder, encode } = require('../protocol');

test('frames UTF-8 across chunks and multiple messages', () => {
  const decoder = new Decoder();
  const messages = [{ id: 1, result: '🍎' }, { id: 2, result: 'π' }];
  const bytes = Buffer.concat(messages.map(encode));
  const received = [];
  for (const byte of bytes) received.push(...decoder.push(Buffer.from([byte])));
  assert.deepEqual(received, messages);
  assert.deepEqual(new Decoder().push(bytes), messages);
});
test('rejects invalid framing', () => {
  assert.throws(() => new Decoder().push(Buffer.from('Other: 1\r\n\r\nx')));
  assert.throws(() => new Decoder().push(Buffer.from('Content-Length: 999999999\r\n\r\n')));
});
