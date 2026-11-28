import {Offline, request} from './bridge.js';
import {activeSite, checkSite, fieldAction, embeddedFrames, providerKey, watchProvider, detachProviders, site} from './site.js';

const $ = id => document.getElementById(id);
const status = text => { $('status').textContent = text; };
let ctx, code, timer, busy = false;
const call = async body => {
  await checkSite(ctx);
  return request(code, {...body, origin:ctx.origin});
};
function hideSecret() {
  clearTimeout(timer);
  $('secret').textContent = ''; $('secret').hidden = true;
  $('show').textContent = $('field').value ? '显示所选字段' : '显示密码'; $('show').setAttribute('aria-pressed','false');
}
function on(id, event, fn) {
  $(id).addEventListener(event, async e => {
    e.preventDefault();
    if (busy) return;
    busy = true;
    try { await fn(); } catch (err) {
      if (err instanceof Offline) pairing(); else hideSecret();
      status(err.message);
    }
    finally { busy = false; }
  });
}
function pairing() {
  hideSecret(); $('pair').hidden = false; $('vault').hidden = true;
}
async function revokeWatchers() {
  const session = await chrome.storage.session.get(null);
  await chrome.storage.session.clear();
  const embeds = Object.keys(session).filter(k => k.startsWith('embed:')).map(k => k.slice(6).split('|'));
  await Promise.allSettled(embeds.map(([owner, provider]) => detachProviders(owner,[provider])));
  const tabs = await chrome.tabs.query({});
  await Promise.allSettled(tabs.filter(t => {
    try { return session[`remember:${new URL(t.url).origin}`] || session[`arm:${t.id}`]; }
    catch { return false; }
  }).map(t => chrome.scripting.executeScript({target:{tabId:t.id, frameIds:[0]}, func:() => {
    globalThis.upassSiteSave?.abort(); globalThis.upassNextSubmit?.abort();
  }})));
}
const rememberKey = () => `remember:${ctx.origin}`;
const hostPattern = () => `https://${new URL(ctx.origin).hostname}/*`;
function rememberUI(wanted, active) {
  $('remember').checked = wanted;
  $('allowRemember').hidden = !wanted || active;
  $('arm').disabled = active;
}
async function syncRemember() {
  const key = rememberKey();
  const state = await chrome.storage.session.get(['code', key]);
  if (state.code !== code) throw Error('配对已变更，请重新打开扩展。');
  const wanted = state[key] !== false;
  const granted = wanted && await chrome.permissions.contains({origins:[hostPattern()]});
  rememberUI(wanted, false);
  if (!granted) return;
  const token = state[key] || crypto.randomUUID();
  await fieldAction(ctx, 'watch', {token});
  if (!state[key]) await chrome.storage.session.set({[key]:token});
  await chrome.storage.session.remove(armKey());
  rememberUI(true, true);
}
async function list(entries) {
  entries ??= (await call({op:'list'})).entries;
  await checkSite(ctx);
  resetFields(); $('entries').replaceChildren(...entries.map(e => new Option(`${e.title} · ${e.account}`, e.id)));
  if (!entries.length) $('entries').add(new Option('此站点尚无登录条目',''));
  for (const id of ['entries','fill','show','verify','more']) $(id).disabled = !entries.length;
  $('auto').checked = (await chrome.storage.session.get(`auto:${ctx.origin}`))[`auto:${ctx.origin}`] === code;
  await syncRemember();
  await describePage();
  const {lastSubmit} = await chrome.storage.session.get('lastSubmit');
  $('receipt').hidden = !lastSubmit || (lastSubmit.origin !== ctx.origin && lastSubmit.owner !== ctx.origin) || Date.now() - lastSubmit.at > 300000;
  $('receipt').textContent = $('receipt').hidden ? '' : lastSubmit.text;
  await chrome.action.setBadgeText({tabId:ctx.tabId, text:''});
  await syncArm(); $('providerList').replaceChildren();
  $('vault').hidden = false; $('pair').hidden = true; $('forget').hidden = false;
  status(entries.length ? `已校验站点来源 · ${entries.length} 个匹配条目` : '此站点尚无登录条目。');
}
const get = () => call({op:'get', id:$('entries').value});
on('pair', 'submit', async () => {
  code = $('code').value; $('code').value = '';
  const {entries} = await call({op:'list'}); // Authenticate before creating the session or installing watchers.
  await revokeWatchers();
  await chrome.storage.session.set({code, ...($('pairRemember').checked ? {} : {[rememberKey()]:false})});
  await list(entries);
});
on('forget', 'click', async () => {
  await revokeWatchers(); code = null; pairing(); $('forget').hidden = true;
  status('本扩展的配对与自动填充设置已清除。要吊销配对码，请在 Upass 中断开扩展。');
});
function resetFields() {
  $('field').replaceChildren(); $('fieldOptions').hidden = true; hideSecret();
}
on('more','click', async () => {
  resetFields();
  const id = $('entries').value;
  const {names, otp} = await call({op:'fields', id});
  if ($('entries').value !== id) return;
  if (!otp && !names.length) return status('此条目没有其他保密字段或验证码。');
  $('field').add(new Option('密码',''));
  if (otp) $('field').add(new Option('当前一次性验证码','otp'));
  names.forEach((name,i) => $('field').add(new Option(name,String(i))));
  $('fieldOptions').hidden = false; $('field').focus();
});
on('show', 'click', async () => {
  if (!$('secret').hidden) return hideSecret();
  const id = $('entries').value, field = $('field').value;
  const {secret, warning, until} = !field ? await get() : await call(field === 'otp' ? {op:'otp', id} : {op:'field', id, index:Number(field), name:$('field').selectedOptions[0].text});
  await checkSite(ctx);
  if ($('entries').value !== id || $('field').value !== field) return;
  $('secret').textContent = secret; $('secret').hidden = false;
  $('show').textContent = '隐藏'; $('show').setAttribute('aria-pressed','true');
  timer = setTimeout(hideSecret, Math.min(15000, (until ?? Infinity) - Date.now())); status(warning ?? '已临时显示，最迟 15 秒后隐藏。');
});
for (const [id, op] of [['fill','fill'],['verify','verify']]) on(id, 'click', async () => {
  hideSecret(); const {documentId} = await fieldAction(ctx, 'probe');
  const credential = await get();
  const {result} = await fieldAction(ctx, op, credential, documentId);
  const msg = op === 'fill'
    ? result ? '已填充并核对，尚未提交。' : '页面更改了输入框，未能确认填充。请检查后再登录。'
    : result ? '账号和密码与库中一致。' : '账号或密码与库中不一致。';
  status(credential.warning ? `${msg} 提醒：${credential.warning}` : msg);
});
const armKey = () => `arm:${ctx.tabId}`;
async function syncArm() {
  const grant = (await chrome.storage.session.get(armKey()))[armKey()];
  const armed = grant && grant.origin === ctx.origin && grant.until > Date.now();
  $('arm').textContent = armed ? '取消本次提交保存' : '仅在下次提交此表单时保存';
  return armed;
}
on('arm','click', async () => {
  await checkSite(ctx);
  if (await syncArm()) {
    await chrome.storage.session.remove(armKey());
    await chrome.scripting.executeScript({target:{tabId:ctx.tabId, frameIds:[0]}, func:() => { globalThis.upassNextSubmit?.abort(); }});
    await syncArm(); return status('已取消，提交时不会保存。');
  }
  const {documentId} = await fieldAction(ctx, 'probe');
  const grant = {origin:ctx.origin, documentId, until:Date.now()+120000, token:crypto.randomUUID()};
  await chrome.storage.session.set({[armKey()]:grant});
  try { await fieldAction(ctx, 'arm', {until:grant.until, token:grant.token}, documentId); }
  catch (err) { await chrome.storage.session.remove(armKey()); throw err; }
  await syncArm(); status('已授权此表单一次：请在 2 分钟内登录。离开此页即失效。');
});
on('save','click', async () => {
  const {result} = await fieldAction(ctx, 'save');
  await call({op:'save', ...result}); await list(); status('已将账号、密码和此站点来源保存到本机保管库。');
});
async function describePage() {
  try {
    await fieldAction(ctx, 'probe');
    $('support').textContent = '已识别密码表单。提交时保存与自动填充是两个独立选项。';
  } catch {
    $('support').textContent = '当前未识别到标准密码表单。若是本站的密码框，确认已授权后点「登录」；若是嵌入页，在下方检查并授权登录来源。扫码和验证码本身不提供密码。';
    $('providers').open = true;
  }
}
on('scan','click', async () => {
  const frames = await embeddedFrames(ctx);
  const list = $('providerList'); list.replaceChildren();
  for (const origin of new Set(frames.map(f => site(f.url)))) {
    const key = providerKey(ctx.origin, origin);
    const label = document.createElement('label'); label.className = 'switch';
    const box = document.createElement('input'); box.type = 'checkbox';
    box.checked = Boolean((await chrome.storage.session.get(key))[key]);
    label.append(box, ` 记住来自 ${origin} 的新账号`); list.append(label);
    box.onchange = async () => {
      box.disabled = true;
      try {
        if (!box.checked) {
          await chrome.storage.session.remove(key);
          await detachProviders(ctx.origin,[origin]);
          status('已撤销此嵌入来源的自动保存。'); return;
        }
        const origins = [...new Set([ctx.origin,origin].map(o => `https://${new URL(o).hostname}/*`))];
        if (!await chrome.permissions.request({origins})) throw Error('未获所选来源授权。');
        const targets = (await embeddedFrames(ctx)).filter(f => site(f.url) === origin);
        const token = crypto.randomUUID(); await chrome.storage.session.set({[key]:token});
        const result = await Promise.allSettled(targets.map(f => watchProvider(ctx, f, token)));
        if (!result.some(r => r.status === 'fulfilled' && r.value)) throw Error('该嵌入页已切换或不可访问，请重新检查。');
        status(`本次配对中，将按 ${origin} 保存此嵌入页提交的新账号。`);
      } catch (err) { await chrome.storage.session.remove(key); box.checked = false; status(err.message); }
      finally { box.disabled = false; }
    };
  }
  status(frames.length ? '请核对域名后勾选实际输入密码的登录来源。' : '当前没有可授权的 HTTPS 嵌入页。');
});
async function changeRemember() {
  const box = $('remember'), flag = rememberKey(), pattern = hostPattern();
  box.disabled = $('allowRemember').disabled = true;
  try {
    if (box.checked) {
      if (!await chrome.permissions.request({origins:[pattern]})) throw Error('未授权站点访问。');
      await checkSite(ctx);
      await chrome.storage.session.remove(flag);
      await syncRemember();
      status('已启用自动记住。此站点以后提交支持的密码表单时，不必再打开弹窗。');
    } else {
      await chrome.storage.session.set({[flag]:false}); // Explicit opt-out lasts for this pairing.
      rememberUI(false, false);
      await Promise.allSettled((await chrome.tabs.query({url:pattern})).filter(t => new URL(t.url).origin === ctx.origin).map(t =>
        chrome.scripting.executeScript({target:{tabId:t.id, frameIds:[0]}, func:() => globalThis.upassSiteSave?.abort()})));
      status('已关闭此站点的自动记住。');
    }
  } catch (err) { await chrome.storage.session.set({[flag]:false}); rememberUI(false, false); status(err.message); }
  finally { box.disabled = $('allowRemember').disabled = false; }
}
$('remember').addEventListener('change', changeRemember);
$('allowRemember').addEventListener('click', changeRemember);
$('auto').addEventListener('change', async () => {
  const box = $('auto'); box.disabled = true;
  const flag = `auto:${ctx.origin}`;
  try {
    if (box.checked) {
      // Request just this host directly inside the user gesture. Chrome host
      // grants span ports; our policy above and the vault both require an exact origin.
      const pattern = `https://${new URL(ctx.origin).hostname}/*`;
      if (!await chrome.permissions.request({origins:[pattern]})) throw Error('未授权站点访问。');
      await checkSite(ctx); await chrome.storage.session.set({[flag]:code});
    } else await chrome.storage.session.remove(flag);
    status(box.checked ? '已启用：下次打开此站点，唯一匹配的账号会自动填充。' : '已关闭此站点的自动填充。');
  } catch (err) { box.checked = false; status(err.message); }
  finally { box.disabled = false; }
});
$('entries').addEventListener('change', resetFields);
$('field').addEventListener('change', hideSecret);
window.addEventListener('pagehide', hideSecret);
document.addEventListener('visibilitychange', () => { if (document.hidden) hideSecret(); });
try {
  ctx = await activeSite(); $('origin').textContent = ctx.origin;
  ({code} = await chrome.storage.session.get('code'));
  if (code) { $('forget').hidden = false; try { await list(); } catch (err) { pairing(); status(err.message); } }
  else pairing();
} catch (err) { status(err.message); }
