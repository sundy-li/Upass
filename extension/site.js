import {loginForm} from './forms.js';

export function site(url) {
  try {
    const u = new URL(url);
    return u.protocol === 'https:' && !u.username && !u.password ? u.origin : null;
  } catch { return null; }
}

export async function activeSite() {
  const [tab] = await chrome.tabs.query({active:true, lastFocusedWindow:true});
  const origin = site(tab?.url);
  if (!origin || tab.incognito) throw Error('请在普通窗口打开 HTTPS 登录页。');
  return {tabId:tab.id, origin};
}

export async function checkSite(ctx) {
  const active = await activeSite();
  if (active.tabId !== ctx.tabId || active.origin !== ctx.origin) throw Error('当前站点已变更，请重新打开扩展。');
}

export async function embeddedFrames(ctx) {
  await checkSite(ctx);
  return (await chrome.webNavigation.getAllFrames({tabId:ctx.tabId}) ?? []).filter(f =>
    f.frameId !== 0 && f.documentLifecycle === 'active' && site(f.url));
}

export const providerKey = (owner, provider) => `embed:${owner}|${provider}`;

export async function detachProviders(owner, origins) {
  const tabs = await chrome.tabs.query({url:`https://${new URL(owner).hostname}/*`});
  await Promise.allSettled(tabs.filter(t => site(t.url) === owner).map(async tab => {
    const frames = await chrome.webNavigation.getAllFrames({tabId:tab.id}) ?? [];
    await Promise.allSettled(frames.filter(f => f.frameId && origins.includes(site(f.url))).map(f =>
      chrome.scripting.executeScript({target:{tabId:tab.id, documentIds:[f.documentId]}, func:() => globalThis.upassSiteSave?.abort()})));
  }));
}

export async function watchProvider(ctx, frame, token) {
  await checkSite(ctx);
  const provider = site(frame.url);
  const [result] = await chrome.scripting.executeScript({target:{tabId:ctx.tabId, documentIds:[frame.documentId]},
    func:loginForm, args:[provider,'watch',{token, owner:ctx.origin}]});
  return result?.result === true;
}

export async function fieldAction(ctx, op, credential, documentId) {
  await checkSite(ctx);
  const target = documentId ? {tabId:ctx.tabId, documentIds:[documentId]} : {tabId:ctx.tabId, frameIds:[0]};
  const [frame] = await chrome.scripting.executeScript({target, func:loginForm, args:[ctx.origin, op, credential ?? null]});
  if (frame?.result == null) throw Error('没有可用的同源登录表单，或输入框已有其他内容。');
  return frame;
}
