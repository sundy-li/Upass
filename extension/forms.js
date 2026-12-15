// Serialized by chrome.scripting.executeScript: keep this function self-contained.
export function loginForm(origin, op, credential, submittedForm, button) {
  if (!isSecureContext || location.protocol !== 'https:' || self.origin !== origin || location.origin !== origin) return null;
  // Only a save watcher may enter a separately authorized provider frame. Never
  // return stored credentials to an iframe. Reject opaque or unrelated ancestors.
  if (window !== top) {
    const chain = [...location.ancestorOrigins];
    if (!['watch','save-event'].includes(op) || chain.at(-1) !== credential?.owner ||
        chain.some(o => o !== origin && o !== credential.owner)) return null;
  } else if (credential?.owner && credential.owner !== origin) return null;
  if (op !== 'watch' && document.visibilityState !== 'visible') return null;
  if (op === 'watch' || op === 'unwatch') {
    globalThis.upassSiteSave?.abort();
    if (op === 'unwatch') return true;
    globalThis.upassNextSubmit?.abort();
    const controller = new AbortController();
    globalThis.upassSiteSave = controller;
    const options = {signal:controller.signal, capture:true};
    window.addEventListener('pagehide', () => controller.abort(), {...options, once:true});
    const send = (event, form, control) => {
      if (!event.isTrusted || !navigator.userActivation.isActive) return;
      const value = loginForm(origin, 'save-event', credential, form, control);
      if (value) chrome.runtime.sendMessage({type:'remember-site', token:credential.token, ...value}).catch(() => {});
    };
    window.addEventListener('submit', event => {
      if (event.target instanceof HTMLFormElement) send(event, event.target);
    }, options);
    window.addEventListener('click', event => {
      const control = event.target.closest?.('button,input[type=button],input[type=submit],a,[role=button]');
      if (!control || !/^(?:登录|登錄|登入|立即登录|安全登录|sign in|log in|login)$/i.test(
          (control.innerText || control.value || control.getAttribute('aria-label') || '').trim().replace(/\s+/g, ' ').replace(/登 (录|錄)/, '登$1'))) return;
      if (control.form && control.type === 'submit' && control.form.method === 'post') return; // native submit checks validity first
      send(event, control.form ?? null, control);
    }, options);
    return true;
  }
  if (op === 'wait') {
    if (loginForm(origin, 'probe', null)) return true;
    // Hydrated/SPA pages can mount the login form after tabs.onUpdated(complete).
    // Watch structure only; never read typed values or observe indefinitely.
    return new Promise(resolve => {
      let pending;
      const observer = new MutationObserver(() => {
        if (!pending) pending = setTimeout(() => {
          pending = 0;
          if (loginForm(origin, 'probe', null)) finish(true);
        }, 100);
      });
      const timeout = setTimeout(() => finish(null), 8000);
      const stop = () => finish(null);
      function finish(result) {
        observer.disconnect(); clearTimeout(pending); clearTimeout(timeout);
        window.removeEventListener('pagehide', stop); resolve(result);
      }
      window.addEventListener('pagehide', stop, {once:true});
      observer.observe(document.documentElement, {subtree:true, childList:true, attributes:true, attributeFilter:['hidden','type','autocomplete','method','style','class']});
    });
  }
  const usable = input => {
    return !input.matches(':disabled,[readonly]') && !input.closest('[hidden],[inert]') &&
      input.checkVisibility({opacityProperty:true, visibilityProperty:true, contentVisibilityAuto:true}) &&
      [...input.getClientRects()].some(rect => rect.width > 0 && rect.height > 0);
  };
  const sameSite = value => {
    try { const u = new URL(value, document.baseURI); return u.protocol === 'https:' && u.origin === origin && !u.username && !u.password; }
    catch { return false; }
  };
  const safeDestination = form => sameSite(form.action) && ![...form.elements].some(el =>
    (el.hasAttribute('formmethod') && el.formMethod !== 'post') ||
    (el.hasAttribute('formaction') && !sameSite(el.formAction)));
  if (op === 'otp-probe' || op === 'otp-fill') {
    const fields = [...document.querySelectorAll('input[autocomplete~="one-time-code" i]')].filter(usable);
    if (fields.length !== 1) return null;
    const [input] = fields, form = input.form;
    if (input.type !== 'text' || input.value || form?.method !== 'post' || !safeDestination(form)) return null;
    if (op === 'otp-probe') return true;
    if (!/^\d{6}(?:\d{2})?$/.test(credential.secret) || !Number.isFinite(credential.until) || Date.now() >= credential.until ||
        (input.maxLength >= 0 && input.maxLength < credential.secret.length)) return null;
    input.value = credential.secret;
    input.dispatchEvent(new Event('input', {bubbles:true}));
    return input.isConnected && input.value === credential.secret;
  }
  if (['new-probe','new-fill','new-read'].includes(op)) {
    const boxes = [...document.querySelectorAll('input[type="password"][autocomplete~="new-password" i]')].filter(usable);
    if (!boxes.length || boxes.length > 2) return null;
    const form = boxes[0].form;
    if (form?.method !== 'post' || !safeDestination(form) || boxes.some(b => b.form !== form)) return null;
    const users = [...form.elements].filter(el => el instanceof HTMLInputElement && ['email','text','tel'].includes(el.type) &&
      /(?:^|\s)(username|email)(?:\s|$)/i.test(el.autocomplete) && usable(el));
    if (users.length !== 1 || !users[0].value.trim()) return null;
    if (op === 'new-read') return boxes[0].value && boxes[0].value.length <= 8192 && boxes.every(b => b.value === boxes[0].value)
      ? {account:users[0].value, secret:boxes[0].value} : null;
    if (boxes.some(b => b.value || (b.maxLength >= 0 && b.maxLength < 24))) return null;
    if (op === 'new-probe') return true;
    if (credential.secret?.length !== 24) return null;
    for (const b of boxes) b.value = credential.secret;
    for (const b of boxes) b.dispatchEvent(new Event('input',{bubbles:true}));
    return boxes.every(b => b.isConnected && b.value === credential.secret);
  }
  const inputs = submittedForm ? [...submittedForm.elements] : [...document.querySelectorAll('input')];
  const pwds = inputs.filter(el => el instanceof HTMLInputElement && el.type === 'password' && usable(el));
  if (pwds.length !== 1) return null;
  const pass = pwds[0], form = pass.form;
  if ((submittedForm && submittedForm !== form) || pass.autocomplete.split(/\s+/).some(t => ['new-password','one-time-code'].includes(t))) return null;
  const jsClick = op === 'save-event' && button && usable(button);
  if (!form && !jsClick) return null;
  let scope = form;
  if (jsClick) {
    if (button instanceof HTMLAnchorElement && button.hasAttribute('href') && !['', '#'].includes(button.getAttribute('href'))) return null;
    if (form && button.form !== form && !form.contains(button)) return null;
    if (!form) {
      // Require a local component, not a page-wide guess across unrelated inputs.
      scope = pass.parentElement;
      while (scope && !scope.contains(button)) scope = scope.parentElement;
      if (!scope || scope === document.body || scope === document.documentElement) return null;
    }
  }
  const fields = form ? [...form.elements] : [...scope.querySelectorAll('input')].filter(el => !el.form);
  // A native GET can put even an HTTPS password into history and server logs.
  if (form && ((form.method !== 'post' && !(jsClick && button.type === 'button' && !form.hasAttribute('method') && !form.hasAttribute('action'))) ||
    !safeDestination(form))) return null;
  const users = fields.filter(el => el instanceof HTMLInputElement && ['text','email','tel'].includes(el.type) && usable(el));
  const named = users.filter(el => /(?:^|\s)(username|email)(?:\s|$)/.test(el.autocomplete));
  const choices = named.length ? named : users.filter(el => ['', 'on', 'off'].includes(el.autocomplete));
  if (choices.length !== 1) return null;
  const user = choices[0];
  if (op === 'probe') return true;
  if (op === 'arm') {
    // This listener exists only after an explicit popup gesture, in one top-level
    // document, for one identified form. No account/password is cached while waiting.
    globalThis.upassNextSubmit?.abort();
    const controller = new AbortController();
    globalThis.upassNextSubmit = controller;
    const stop = () => controller.abort();
    const timer = setTimeout(stop, Math.max(0, credential.until - Date.now()));
    controller.signal.addEventListener('abort', () => { clearTimeout(timer); delete globalThis.upassNextSubmit; }, {once:true});
    window.addEventListener('pagehide', stop, {once:true, signal:controller.signal});
    document.addEventListener('submit', event => {
      if (!event.isTrusted || !navigator.userActivation.isActive || event.target !== form) return;
      stop();
      if (Date.now() >= credential.until || !form.isConnected || user.form !== form || pass.form !== form) return;
      // Re-run discovery and destination checks at submit, not just at arming.
      const value = loginForm(origin, 'save', null);
      if (value && user.value === value.account && pass.value === value.secret) {
        chrome.runtime.sendMessage({type:'remember-once', token:credential.token, ...value}).catch(() => {});
      }
    }, {capture:true, signal:controller.signal});
    return true;
  }
  if (op === 'save' || op === 'save-event') return user.value.trim() && pass.value && user.value.length <= 8192 && pass.value.length <= 8192
    ? {account:user.value, secret:pass.value} : null;
  if (op === 'verify') return user.value === credential.account && pass.value === credential.secret;
  if (op !== 'fill' || !credential.secret || (user.value && user.value !== credential.account) || (pass.value && pass.value !== credential.secret)) return null;
  if (user.value === credential.account && pass.value === credential.secret) return true;
  user.value = credential.account;
  pass.value = credential.secret;
  for (const el of [user, pass]) for (const event of ['input','change']) el.dispatchEvent(new Event(event, {bubbles:true}));
  // Allow controlled inputs to re-render. Never report success if validation or
  // a site handler cleared the values, replaced the fields or changed the form.
  return new Promise(resolve => setTimeout(() => resolve(
    user.isConnected && pass.isConnected && user.form === form && pass.form === form &&
    location.origin === origin && sameSite(form.action) &&
    user.value === credential.account && pass.value === credential.secret
  ), 0));
}
