import {trusted, state as pairingState, sitePref, clearTrust, rememberTrust} from './trust.js';
import {Locked, Offline, request} from './bridge.js';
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
      showError(err);
    }
    finally { busy = false; }
  });
}
function showError(err) {
  if (err instanceof Locked || (trusted(code) && err instanceof Offline)) {
    resetFields(); $('entries').replaceChildren(); $('vault').hidden=true; $('pair').hidden=true;
    $('locked').hidden=false; $('wake').hidden=!(err instanceof Locked); $('forget').hidden=false;
    status(err instanceof Locked ? err.message : '信任已保留。请打开 Upass 并解锁原保管库。如果已撤销信任，请断开后重新配对。');
  } else {if (err instanceof Offline) pairing(); else hideSecret(); status(err.message);}
}
function pairing() {
  $('locked').hidden=true; hideSecret(); $('pair').hidden = false; $('vault').hidden = true;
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
  const state = await pairingState(['code', key]);
  if (state.code !== code) throw Error('配对已变更，请重新打开扩展。');
  const wanted = state[key] !== false;
  const granted = wanted && await chrome.permissions.contains({origins:[hostPattern()]});
  rememberUI(wanted, false);
  if (!granted) return;
  const token = state[key] || crypto.randomUUID();
  try { await fieldAction(ctx, 'watch', {token}); }
  catch { return '本站未能启用自动记住，请检查网站访问权限后重试。'; }
  if (!state[key]) await sitePref(code,key,token);
  await chrome.storage.session.remove(armKey());
  rememberUI(true, true);
}
async function list(entries) {
  entries ??= (await call({op:'list'})).entries;
  await checkSite(ctx);
  resetFields(); $('entries').replaceChildren(...entries.map(e => new Option(`${e.title} · ${e.account}`, e.id)));
  if (!entries.length) $('entries').add(new Option('此站点尚无登录条目',''));
  for (const id of ['entries','fill','fillOtp','show','verify','more','updateNew']) $(id).disabled = !entries.length;
  $('auto').checked = (await pairingState(`auto:${ctx.origin}`))[`auto:${ctx.origin}`] === code;
  // A site-access or injection error does not invalidate an authenticated pairing.
  const rememberStatus = await syncRemember();
  await describePage();
  const {lastSubmit} = await chrome.storage.session.get('lastSubmit');
  $('receipt').hidden = !lastSubmit || (lastSubmit.origin !== ctx.origin && lastSubmit.owner !== ctx.origin) || Date.now() - lastSubmit.at > 300000;
  $('receipt').textContent = $('receipt').hidden ? '' : lastSubmit.text;
  await chrome.action.setBadgeText({tabId:ctx.tabId, text:''});
  await syncArm(); $('providerList').replaceChildren();
  $('locked').hidden=true; $('vault').hidden = false; $('pair').hidden = true; $('forget').hidden = false;
  status(`已连接本机 Upass · ${entries.length} 个匹配条目。${rememberStatus ?? (!$('allowRemember').hidden ? '尚未获得本站授权，暂不会自动保存。' : $('remember').checked ? '已启用本站自动记住。' : '本站自动记住已关闭。')}`);
}
const get = () => call({op:'get', id:$('entries').value});
on('pair', 'submit', async () => {
  const input = $('code').value.trim(); $('code').value = '';
  // Start the narrow host prompt within the submit gesture, before async bridge I/O.
  // A denial must not prevent a manual pairing. No watcher or session until authentication.
  const wanted = $('pairRemember').checked;
  if (wanted) await chrome.permissions.request({origins:[hostPattern()]}).catch(() => false);
  await checkSite(ctx);
  if (input.startsWith('T1.')) {
    const {ticket}=await request(input.slice(3),{op:'enroll',origin:ctx.origin});
    code=await rememberTrust(ticket);
  } else {
    await request(input,{op:'list',origin:ctx.origin});
    await clearTrust(); code=input;
  }
  await revokeWatchers();
  await chrome.storage.session.set({code});
  if (!wanted) await sitePref(code,rememberKey(),false);
  await list();
});
on('forget', 'click', async () => {
  await clearTrust(); await revokeWatchers(); code = null; pairing(); $('forget').hidden = true;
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
on('fillOtp', 'click', async () => {
  hideSecret();
  const id = $('entries').value;
  const {documentId} = await fieldAction(ctx, 'otp-probe');
  const current = await call({op:'otp', id});
  if (id !== $('entries').value) return;
  const {result} = await fieldAction(ctx, 'otp-fill', current, documentId);
  status(result ? '已填入当前验证码。Upass 不会代为提交。' : '页面已变化，请检查验证码框。');
});
on('generateNew','click', async () => {
  const {documentId} = await fieldAction(ctx, 'new-probe');
  // Uniform choice over a 64-character alphabet; never record this draft in extension storage.
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  const secret = Array.from(crypto.getRandomValues(new Uint8Array(24)), b => alphabet[b & 63]).join('');
  const {result} = await fieldAction(ctx, 'new-fill', {secret}, documentId);
  status(result ? '新密码已填入网页，尚未保存或提交。' : '网页已变化，请检查新密码框。');
});
for (const [button,update] of [['saveNew',false],['updateNew',true]]) on(button,'click', async () => {
  const id = $('entries').value;
  const {result,documentId} = await fieldAction(ctx,'new-read');
  const previous = update ? await call({op:'get',id}) : null;
  if (previous && (previous.account !== result.account || id !== $('entries').value)) throw Error('所选账号与表单不一致，未更新。');
  const again = (await fieldAction(ctx,'new-read',null,documentId)).result;
  if (result.secret !== again.secret || result.account !== again.account || (update && id !== $('entries').value)) throw Error('网页或选择已变化，未保存。');
  await call(update ? {op:'update',id,previous:previous.secret,...result} : {op:'save',...result});
  await list(); status(update ? '已更新所选账号；原密码保留在条目历史中。' : '已保存新账号，未提交网页。');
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
      await sitePref(code,flag,undefined);
      const issue = await syncRemember();
      status(issue ?? '已启用自动记住。此站点以后提交支持的密码表单时，不必再打开弹窗。');
    } else {
      await sitePref(code,flag,false); // Explicit opt-out lasts for this pairing.
      rememberUI(false, false);
      await Promise.allSettled((await chrome.tabs.query({url:pattern})).filter(t => new URL(t.url).origin === ctx.origin).map(t =>
        chrome.scripting.executeScript({target:{tabId:t.id, frameIds:[0]}, func:() => globalThis.upassSiteSave?.abort()})));
      status('已关闭此站点的自动记住。');
    }
  } catch (err) { await sitePref(code,flag,false); rememberUI(false, false); status(err.message); }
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
      await checkSite(ctx); await sitePref(code,flag,code);
    } else await sitePref(code,flag,undefined);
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
  ({code} = await pairingState('code'));
  if (code) { $('forget').hidden = false; try { await list(); } catch (err) { showError(err); } }
  else pairing();
} catch (err) { status(err.message); }
on('wake','click',async()=>{await call({op:'focus'}); status('请在 Upass 桌面窗口解锁，然后返回此站点。');});
// Never extend desktop idle time. Poll only while a trusted popup is actually open.
setInterval(async()=>{
  if (!ctx || !trusted(code) || busy || document.hidden) return;
  busy=true;
  try {await call({op:'status'}); if (!$('locked').hidden) await list();}
  catch(e){showError(e);} finally{busy=false;}
},2000);
