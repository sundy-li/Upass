const encoder = new TextEncoder();
export class Offline extends Error {
  constructor() { super('未连接。请解锁 Upass，在设置中启用本次配对并复制新的配对码。'); }
}

// One server challenge, one authenticated request, one bound response per socket.
export async function request(code, body) {
  if (!/^[A-Za-z0-9_-]{43}$/.test(code ?? '')) throw new Offline();
  const raw = Uint8Array.from(atob(code.replaceAll('-', '+').replaceAll('_', '/')), c => c.charCodeAt(0));
  const key = await crypto.subtle.importKey('raw', raw, 'AES-GCM', false, ['encrypt', 'decrypt']);
  raw.fill(0);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const socket = new WebSocket('ws://127.0.0.1:47631/v1');
  socket.binaryType = 'arraybuffer';
  return new Promise((resolve, reject) => {
    let challenge, stage = 0;
    const timer = setTimeout(() => end(new Offline()), 6000);
    function end(err, value) {
      clearTimeout(timer);
      socket.onclose = socket.onerror = socket.onmessage = null;
      socket.close();
      if (err) reject(err); else resolve(value);
    }
    socket.onclose = socket.onerror = () => end(new Offline());
    socket.onmessage = async ({data}) => {
      try {
        const bytes = new Uint8Array(data);
        if (stage === 0 && bytes.length === 32) {
          stage = 1;
          challenge = bytes;
          const ciphertext = new Uint8Array(await crypto.subtle.encrypt({name:'AES-GCM', iv, additionalData:Uint8Array.of(...challenge, 1)}, key, encoder.encode(JSON.stringify(body))));
          const packet = new Uint8Array(12 + ciphertext.length);
          packet.set(iv); packet.set(ciphertext, 12);
          stage = 2; socket.send(packet);
        } else if (stage === 2 && bytes.length >= 28 && bytes.length <= 256 * 1024) {
          stage = 3;
          // The peer may finish the close handshake before WebCrypto resolves.
          socket.onclose = null;
          const plain = await crypto.subtle.decrypt({name:'AES-GCM', iv:bytes.slice(0,12), additionalData:Uint8Array.of(...challenge, 2, ...iv)}, key, bytes.slice(12));
          const reply = JSON.parse(new TextDecoder().decode(plain));
          end(reply.error ? Error(reply.error) : null, reply);
        } else end(new Offline());
      } catch { end(new Offline()); }
    };
  });
}
