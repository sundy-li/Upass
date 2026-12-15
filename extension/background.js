import {state as pairingState} from './trust.js';
import {request} from './bridge.js';
import {site, fieldAction, embeddedFrames, providerKey, watchProvider} from './site.js';

// No global content script or persistent submission listener. Chrome only
// gives us a URL for persistent host grants (or temporary activeTab grants).
function onReady(tab) {
  const origin = site(tab.url);
  if (tab.status !== 'complete' || !origin || !tab.active || tab.incognito) return;
  const ctx = {tabId:tab.id, origin};
  installSave(ctx).catch(() => {});
  autoFill(ctx).catch(() => {}); // Offline, ambiguous or unsupported: leave the page alone.
}
chrome.tabs.onUpdated.addListener((_id, change, tab) => { if (change.status === 'complete') onReady(tab); });
chrome.tabs.onActivated.addListener(({tabId}) => { chrome.tabs.get(tabId).then(onReady).catch(() => {}); });

// Returning from desktop unlock does not necessarily activate a different tab.
chrome.windows.onFocusChanged.addListener(id => {
  if (id !== chrome.windows.WINDOW_ID_NONE)
    chrome.tabs.query({active:true,windowId:id}).then(([t])=>{if(t) onReady(t);}).catch(()=>{});
});

async function installSave(ctx) {
  const flag = `remember:${ctx.origin}`;
  const state = await pairingState(['code', flag]);
  if (!state.code) return;
  if (state[flag]) await fieldAction(ctx, 'watch', {token:state[flag]});
  const keys = Object.keys(await chrome.storage.session.get(null));
  if (keys.some(k => k.startsWith(`embed:${ctx.origin}|`))) {
    await Promise.allSettled((await embeddedFrames(ctx)).map(frame => attachFrame(ctx, frame)));
  }
}

async function attachFrame(ctx, frame) {
  const key = providerKey(ctx.origin, site(frame.url));
  const state = await pairingState(['code', key]);
  if (state.code && state[key]) await watchProvider(ctx, frame, state[key]);
}
// Embedded identity providers can mount or navigate after the outer page is ready.
chrome.webNavigation.onDOMContentLoaded.addListener(frame => {
  if (!frame.frameId) {
    installSave({tabId:frame.tabId, origin:site(frame.url)}).catch(() => {});
  } else attachNavigatedFrame(frame).catch(() => {});
}, {url:[{schemes:['https']}]});
async function attachNavigatedFrame(frame) {
  const tab = await chrome.tabs.get(frame.tabId);
  const origin = site(tab.url);
  if (origin && tab.active && !tab.incognito) await attachFrame({tabId:tab.id, origin}, frame);
}

// Only an isolated extension script in an explicitly authorized document
// can request a save. Origin and tab come from Chrome, not the page.
const consuming = new Set();
chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (!['remember-once','remember-site'].includes(message?.type) || sender.id !== chrome.runtime.id || (sender.frameId !== 0 && message?.type !== 'remember-site') ||
      !sender.tab || sender.tab.incognito || !sender.documentId || !site(sender.url) ||
      typeof message.token !== 'string' || typeof message.account !== 'string' || typeof message.secret !== 'string' ||
      !message.account.trim() || !message.secret || message.account.length > 8192 || message.secret.length > 8192) return;
  const flight = `${message.token}:${sender.documentId}`;
  if (consuming.has(flight)) return;
  consuming.add(flight);
  remember(message, sender).then(() => respond(null), () => respond(null)).finally(() => consuming.delete(flight));
  return true;
});
chrome.tabs.onRemoved.addListener(tabId => { chrome.storage.session.remove(`arm:${tabId}`).catch(() => {}); });
async function remember(message, sender) {
  const key = `arm:${sender.tab.id}`, origin = site(sender.url);
  const owner = sender.frameId === 0 ? origin : site(sender.tab.url);
  if (!owner) return;
  const flag = sender.frameId === 0 ? `remember:${origin}` : providerKey(owner, origin);
  const state = await pairingState(['code', key, flag]);
  if (!state.code || sender.origin !== origin) return;
  if (message.type === 'remember-site') {
    if (state[flag] !== message.token) return;
    const origins = [...new Set([owner, origin].map(o => `https://${new URL(o).hostname}/*`))];
    if (!await chrome.permissions.contains({origins})) return;
  } else {
    const grant = state[key];
    if (!grant || grant.documentId !== sender.documentId || grant.token !== message.token ||
        grant.origin !== origin || grant.until <= Date.now()) return;
    await chrome.storage.session.remove(key);
  }
  let text;
  try {
    await request(state.code, {op:'save', origin, account:message.account, secret:message.secret});
    text = '提交时已记住此站点的登录信息。';
  } catch (err) { text = `未保存：${err.message}`; }
  if ((await pairingState('code')).code === state.code) {
    if (sender.frameId !== 0) text += ` 登录来源：${origin}`;
    await chrome.storage.session.set({lastSubmit:{origin, owner, text, at:Date.now()}});
    await chrome.action.setBadgeText({tabId:sender.tab.id, text:text.startsWith('未保存') ? '!' : '✓'});
  }
}

async function autoFill(ctx) {
  const flag = `auto:${ctx.origin}`;
  const state = await pairingState(['code', flag]);
  if (!state.code || state[flag] !== state.code) return;
  const frame = await fieldAction(ctx, 'wait');
  const live = await pairingState(['code', flag]);
  if (live.code !== state.code || live[flag] !== state.code) return;
  const call = body => request(state.code, {...body, origin:ctx.origin});
  const {entries} = await call({op:'list'});
  if (entries.length !== 1) return;
  const credential = await call({op:'get', id:entries[0].id});
  const current = await pairingState(['code', flag]);
  if (current.code !== state.code || current[flag] !== state.code ||
      !await chrome.permissions.contains({origins:[`https://${new URL(ctx.origin).hostname}/*`]})) return;
  await fieldAction(ctx, 'fill', credential, frame.documentId);
}
