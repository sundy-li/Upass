import {trusted, grantFor, importSecret} from './trust.js';
export class Locked extends Error { constructor(){super('保管库已锁定。请在 Upass 中解锁，无需重新配对。');} }
const encoder = new TextEncoder();
export class Offline extends Error {
  constructor(message = '未连接到本机 Upass。请解锁桌面端并启用扩展配对，然后重试连接。') { super(message); }
}

// One server challenge, one authenticated request, one bound response per socket.
export async function request(code, body) {
  const grant=trusted(code) ? await grantFor(code) : null;
  let key=grant?.key;
  if (!key) {
    if (trusted(code)) throw new Offline('浏览器信任已清除。');
    const raw=await importSecret(code);
    key=await crypto.subtle.importKey('raw',raw,'AES-GCM',false,['encrypt','decrypt']); raw.fill(0);
  }
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const socket = new WebSocket('ws://127.0.0.1:47631/v1');
  socket.binaryType = 'arraybuffer';
  return new Promise((resolve, reject) => {
    let challenge, locked=false, stage = 0;
    const disconnected = () => new Offline(challenge ? '未连接：已联系本机 Upass，但配对未完成。若已重新解锁或更换库，请复制新的配对码。' : undefined);
    const timer = setTimeout(() => end(disconnected()), 6000);
    function end(err, value) {
      clearTimeout(timer);
      socket.onclose = socket.onerror = socket.onmessage = null;
      socket.close();
      if (err) reject(err); else resolve(value);
    }
    socket.onclose = socket.onerror = () => end(disconnected());
    socket.onmessage = async ({data}) => {
      try {
        const bytes = new Uint8Array(data);
        if (stage === 0 && (bytes.length === 32 || (grant && bytes.length===33 && bytes[0]===1))) {
          stage = 1;
          locked = bytes.length===33;
          challenge = locked ? bytes.slice(1) : bytes;
          // A parked peer only receives a status/focus request, never site or form data.
          if (locked) {key=grant.wake;body={op:body.op==='focus'?'focus':'status',origin:''};}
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
          end(locked && reply.locked===true && body.op!=='focus' ? new Locked() : reply.error ? Error(reply.error) : null, reply);
        } else end(disconnected());
      } catch { end(disconnected()); }
    };
  });
}
