// Connection to the Stream Deck / Stream Dock app that runs this plugin.
//
// Both apps start the plugin with `-port N -pluginUUID X -registerEvent E
// -info JSON` and talk JSON over a local WebSocket. Node 20 (what Stream
// Dock bundles) has no WebSocket client, so this is a minimal RFC 6455
// client: text frames, ping/pong and close. Nothing else is needed, and it
// keeps the plugin free of dependencies.
'use strict';

const http = require('http');
const crypto = require('crypto');

const OPCODE_CONTINUATION = 0x0;
const OPCODE_TEXT = 0x1;
const OPCODE_CLOSE = 0x8;
const OPCODE_PING = 0x9;
const OPCODE_PONG = 0xa;

/** Read `-name value` pairs from the command line the app started us with. */
function readLaunchArgs(argv) {
  const args = {};
  for (let i = 2; i < argv.length - 1; i += 1) {
    if (argv[i].startsWith('-')) args[argv[i].replace(/^-+/, '')] = argv[i + 1];
  }
  return {
    port: Number(args.port),
    pluginUUID: args.pluginUUID,
    registerEvent: args.registerEvent,
    info: safeJson(args.info) || {},
  };
}

function safeJson(text) {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

/** Encode one client frame. Clients must mask every frame (RFC 6455 5.3). */
function encodeFrame(opcode, payload) {
  const length = payload.length;
  const header = length < 126 ? 2 : length < 65536 ? 4 : 10;
  const frame = Buffer.alloc(header + 4 + length);
  frame[0] = 0x80 | opcode;
  if (length < 126) {
    frame[1] = 0x80 | length;
  } else if (length < 65536) {
    frame[1] = 0x80 | 126;
    frame.writeUInt16BE(length, 2);
  } else {
    frame[1] = 0x80 | 127;
    frame.writeBigUInt64BE(BigInt(length), 2);
  }
  const mask = crypto.randomBytes(4);
  mask.copy(frame, header);
  for (let i = 0; i < length; i += 1) frame[header + 4 + i] = payload[i] ^ mask[i & 3];
  return frame;
}

/**
 * Split complete frames off the front of `buffer`. Returns the frames and
 * whatever is left over (a frame still arriving).
 */
function decodeFrames(buffer) {
  const frames = [];
  let offset = 0;
  while (buffer.length - offset >= 2) {
    const fin = (buffer[offset] & 0x80) !== 0;
    const opcode = buffer[offset] & 0x0f;
    const masked = (buffer[offset + 1] & 0x80) !== 0;
    let length = buffer[offset + 1] & 0x7f;
    let cursor = offset + 2;
    if (length === 126) {
      if (buffer.length < cursor + 2) break;
      length = buffer.readUInt16BE(cursor);
      cursor += 2;
    } else if (length === 127) {
      if (buffer.length < cursor + 8) break;
      length = Number(buffer.readBigUInt64BE(cursor));
      cursor += 8;
    }
    const maskBytes = masked ? 4 : 0;
    if (buffer.length < cursor + maskBytes + length) break;
    let payload = buffer.subarray(cursor + maskBytes, cursor + maskBytes + length);
    if (masked) {
      const mask = buffer.subarray(cursor, cursor + 4);
      payload = Buffer.from(payload.map((byte, i) => byte ^ mask[i & 3]));
    }
    frames.push({ fin, opcode, payload });
    offset = cursor + maskBytes + length;
  }
  return { frames, rest: buffer.subarray(offset) };
}

/**
 * Connect to the app. `onMessage` gets each parsed JSON message. The app
 * owns our lifetime: when it closes the socket, the plugin exits and the
 * app starts a fresh one when needed.
 */
function connectHost(launch, onMessage) {
  const request = http.request({
    host: '127.0.0.1',
    port: launch.port,
    headers: {
      Connection: 'Upgrade',
      Upgrade: 'websocket',
      'Sec-WebSocket-Key': crypto.randomBytes(16).toString('base64'),
      'Sec-WebSocket-Version': '13',
    },
  });
  const queue = [];
  let socket = null;

  const send = (message) => {
    const frame = encodeFrame(OPCODE_TEXT, Buffer.from(JSON.stringify(message)));
    if (socket) socket.write(frame);
    else queue.push(frame);
  };

  request.on('upgrade', (_response, upgraded, head) => {
    socket = upgraded;
    socket.setNoDelay(true);
    socket.write(
      encodeFrame(
        OPCODE_TEXT,
        Buffer.from(JSON.stringify({ event: launch.registerEvent, uuid: launch.pluginUUID })),
      ),
    );
    for (const frame of queue.splice(0)) socket.write(frame);
    readFrames(socket, head, onMessage);
  });
  request.on('error', () => process.exit(1));
  request.end();
  return { send };
}

function readFrames(socket, head, onMessage) {
  let pending = Buffer.from(head);
  let fragments = [];
  socket.on('data', (chunk) => {
    const { frames, rest } = decodeFrames(Buffer.concat([pending, chunk]));
    pending = rest;
    for (const frame of frames) {
      if (frame.opcode === OPCODE_PING) socket.write(encodeFrame(OPCODE_PONG, frame.payload));
      if (frame.opcode === OPCODE_CLOSE) process.exit(0);
      if (frame.opcode !== OPCODE_TEXT && frame.opcode !== OPCODE_CONTINUATION) continue;
      fragments.push(frame.payload);
      if (!frame.fin) continue;
      const message = safeJson(Buffer.concat(fragments).toString('utf8'));
      fragments = [];
      if (message) onMessage(message);
    }
  });
  socket.on('close', () => process.exit(0));
  socket.on('error', () => process.exit(1));
}

module.exports = { readLaunchArgs, connectHost, encodeFrame, decodeFrames };
