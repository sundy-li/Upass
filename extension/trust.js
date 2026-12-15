// Extension-origin IndexedDB only. CryptoKeys are non-extractable; never store
// a vault key, plaintext pairing code, password, or synced Chrome preference.
const req = r => new Promise((ok,no) => { r.onsuccess=()=>ok(r.result); r.onerror=()=>no(r.error); });
let database;
function db() {
  if (!database) {
    const open=indexedDB.open('upass-browser-trust', 1);
    open.onupgradeneeded=()=>open.result.createObjectStore('grant');
    database=req(open).catch(e=>{database=null;throw e;});
  }
  return database;
}
async function access(mode, fn) {
  const tx=(await db()).transaction('grant',mode);
  const done=new Promise((ok,no)=>{tx.oncomplete=ok; tx.onabort=()=>no(tx.error || Error('浏览器授权没有保存。'));});
  const [result]=await Promise.all([fn(tx.objectStore('grant')),done]); return result;
}
export const trusted = code => typeof code==='string' && code.startsWith('browser:');
export const clearTrust = () => access('readwrite',store=>req(store.clear()));
export async function importSecret(text) {
  if (!/^[A-Za-z0-9_-]{43}$/.test(text)) throw Error('配对码格式不正确。');
  const raw=Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), c=>c.charCodeAt(0));
  return raw;
}
const importAES = raw=>crypto.subtle.importKey('raw',raw,'AES-GCM',false,['encrypt','decrypt']);
export async function rememberTrust(ticket) {
  const raw=await importSecret(ticket);
  const domain=new TextEncoder().encode('Upass browser wake v1\0');
  const data=new Uint8Array(domain.length+32); data.set(domain); data.set(raw,domain.length);
  const wakeBytes=new Uint8Array(await crypto.subtle.digest('SHA-256',data));
  const key=await importAES(raw), wake=await importAES(wakeBytes);
  raw.fill(0); data.fill(0); wakeBytes.fill(0);
  const id='browser:'+crypto.randomUUID();
  await access('readwrite',async store=>{await req(store.clear()); await req(store.put({id,key,wake},'active'));});
  return id;
}
export const grantFor = id=>access('readonly',async store=>{const g=await req(store.get('active'));return g?.id===id ? g : null;});
const durable = k=>k.startsWith('auto:') || k.startsWith('remember:');
// A temporary pairing takes precedence. Persistent site preferences are scoped
// by grant id; a new grant clears them, and old popup handles never resolve it.
export async function state(keys) {
  const selected=Array.isArray(keys)?keys:[keys];
  const session=await chrome.storage.session.get([...new Set(['code',...selected])]);
  if (session.code && !trusted(session.code)) return session;
  return access('readonly',async store=>{
    const grant=await req(store.get('active'));
    if (!grant || (session.code && session.code!==grant.id)) return {...session,code:null};
    session.code=grant.id;
    for (const k of selected.filter(durable)) session[k]=await req(store.get(k));
    return session;
  });
}
export async function sitePref(code,k,value) {
  if (!trusted(code)) {
    if ((await chrome.storage.session.get('code')).code!==code) throw Error('配对已变更。');
    return value===undefined ? chrome.storage.session.remove(k) : chrome.storage.session.set({[k]:value});
  }
  await access('readwrite',async store=>{
    if ((await req(store.get('active')))?.id!==code) throw Error('配对已变更。');
    return value===undefined ? req(store.delete(k)) : req(store.put(value,k));
  });
}
