'use strict';
// Local authenticated controls only. The kernel owns the pinned TLS connection,
// durable snapshots and independent return drafts. This UI never saves a source.
window.ReadMDMobileHandoff = (() => {
  const PROTOCOL = 'readmd-handoff-tls13-rpk-v1', PREFIX = 'READMD1:', LIMIT = 8 * 1024 * 1024;
  const words = {
    zh: {
      title: '设备接力', close: '关闭接力', intro: '同一局域网内，传递内容副本。',
      scope: '审阅记录留本机；回传仅待审，不覆盖原件。',
      transfers: '接力记录', none: '选择接力', send: '发送副本', joinTitle: '加入接力', invitation: '接力邀请', invitationHint: '在另一台 ReadMD 粘贴邀请。仅含地址和公开身份，不含正文或原件路径。',
      join: '连接设备', copy: '复制邀请', refresh: '刷新', code: '比对码', compare: '两端逐字比对，各自确认后才能接收。', check: '我已核对两端比对码一致', confirm: '确认本端', localYes: '本端已确认', localNo: '本端待确认', peerYes: '对端已确认', peerNo: '等待对端',
      receive: '接收副本', openCopy: '打开副本', return: '回传待审', stop: '停止接力', resume: '恢复接力', returns: '待审回传', openReturn: '打开回传 {number}',
      sends: '保留草稿', retry: '重试草稿 {number}', retryHint: '仅重发原冻结稿，不含后续编辑。', retryUnavailable: '暂不支持原编号重试；稿件仍保留，请升级后继续。', acknowledged: '回传稿 {number} 已送达，本机仍保留。',
      receiver: '接收端', sender: '发送端', transfer: '接力 {number} · {role}', waiting: '等待设备连接', pairing: '等待两端确认', ready: '两端已确认，可以接收', received: '副本已保留在本机', stopped: '接力已停止，草稿保留', preparing: '正在准备副本', connecting: '正在连接设备', attention: '接力待处理，内容保留',
      empty: '选择记录继续接力，或发送、加入新接力。', unavailable: '当前内核不支持安全接力。', failed: '未完成，正文和草稿保留。请刷新后重试。', copied: '邀请已复制', copyManual: '请选中邀请并复制。',
      sourceRequired: '请先打开已保存的 Markdown／TXT；新文档请先另存。', reviewBlocked: '待审或冲突尚未处理，修改已保留。请回原标签审阅，本次未发送。', assetsBlocked: '暂存资源尚未保存，请先按原流程保存；本次未发送。', busyBlocked: '编辑、AI 或恢复任务进行中，请稍后重试。', recoveryFailed: '无法确认草稿已保留，本次未发送或切换文档。', changed: '文档或比对身份已变化，请重新核对。', tooLarge: '内容超过 8 MiB 上限。',
      copyRequired: '先打开此接力的接收副本，再回传。', returnSent: '已回传为独立待审稿，原件未改。', returnRetained: '本机保留 {number} 份回传稿，不会自动重发。', receivePending: '接收未完成，恢复数据保留，暂不能打开。', returnPending: '回传核验未完成，暂不能打开。', retained: '关闭或停止不会删除草稿。', comparisonRequired: '先核对比对码，再在两端分别确认。',
      invitationInvalid: '邀请无效，请重新复制完整邀请。', identityChanged: '身份或比对码不匹配，未确认连接。', sourceChanged: '原件已变或授权失效，请重开核对。', resourceDenied: '图片缺失或未获授权，未发送；本地内容保留。', storageFailed: '接力保存失败，已有内容保留。', networkFailed: '连接或身份校验失败。检查网络和邀请后重试，草稿保留。',
    },
    en: {
      title: 'Device handoff', close: 'Close handoff', intro: 'Send a content copy over your local network.',
      scope: 'Review history stays here. Returns are review drafts; originals stay unchanged.',
      transfers: 'History', none: 'Choose handoff', send: 'Send copy', joinTitle: 'Join handoff', invitation: 'Invitation', invitationHint: 'Paste in ReadMD on the other device. Includes an address and public identity, without document content or source paths.',
      join: 'Connect', copy: 'Copy invite', refresh: 'Refresh', code: 'Comparison code', compare: 'Compare the full code, then confirm separately on both devices.', check: 'I checked the full code on both devices', confirm: 'Confirm here', localYes: 'This device confirmed', localNo: 'Confirm this device', peerYes: 'Other device confirmed', peerNo: 'Waiting for peer',
      receive: 'Receive copy', openCopy: 'Open copy', return: 'Return for review', stop: 'Stop handoff', resume: 'Resume handoff', returns: 'Returned drafts', openReturn: 'Open return {number}',
      sends: 'Retained drafts', retry: 'Retry draft {number}', retryHint: 'Resend only the frozen draft, without later edits.', retryUnavailable: 'This kernel cannot retry the original ID. The draft is retained; upgrade to continue.', acknowledged: 'Draft {number} delivered; local copy retained.',
      receiver: 'Receiver', sender: 'Sender', transfer: 'Handoff {number} · {role}', waiting: 'Waiting for a device', pairing: 'Waiting for both confirmations', ready: 'Both confirmed; ready to receive', received: 'Copy retained locally', stopped: 'Handoff stopped; drafts retained', preparing: 'Preparing copy', connecting: 'Connecting', attention: 'Needs attention; content retained',
      empty: 'Choose a handoff, send a copy, or join another.', unavailable: 'Safe handoff is unavailable in this kernel.', failed: 'Not completed. Content and drafts are retained. Refresh before retrying.', copied: 'Invitation copied', copyManual: 'Select and copy the invitation.',
      sourceRequired: 'Open a saved Markdown or TXT file first. Save new documents separately before handoff.', reviewBlocked: 'Pending or conflicting review is retained. Finish it in the original tab first; nothing was sent.', assetsBlocked: 'Save staged resources through the existing flow first. Nothing was sent.', busyBlocked: 'An editing, AI or recovery task is active. Try again later.', recoveryFailed: 'Draft retention could not be confirmed. Nothing was sent or switched.', changed: 'The document or comparison identity changed. Check again.', tooLarge: 'Content exceeds the 8 MiB limit.',
      copyRequired: 'Open this handoff’s received copy before returning edits.', returnSent: 'Returned as a separate review draft. Originals are unchanged.', returnRetained: '{number} return drafts retained locally; none are resent automatically.', receivePending: 'Receive incomplete; recovery data retained. Cannot open yet.', returnPending: 'Return verification incomplete. Cannot open yet.', retained: 'Closing or stopping keeps existing drafts.', comparisonRequired: 'Compare the code and confirm on both devices first.',
      invitationInvalid: 'Invalid invitation. Copy the complete invitation again.', identityChanged: 'Identity or code mismatch. Connection not confirmed.', sourceChanged: 'Original changed or permission expired. Reopen and check.', resourceDenied: 'Image missing or unauthorized. Nothing sent; local content retained.', storageFailed: 'Handoff storage failed; existing content retained.', networkFailed: 'Connection or identity check failed. Check the network and invitation; drafts are retained.',
    },
  };
  const byId = id => document.getElementById('handoff-' + id);
  const current = () => typeof getActiveTab === 'function' ? getActiveTab() : null;
  const contentOf = tab => state.editing && current() === tab ? getEditContent() : (tab?.isDirty ? tab.content : (tab?.original ?? tab?.content ?? ''));
  const samePath = (a, b) => typeof a === 'string' && typeof b === 'string' && a.replace(/\\/g, '/') === b.replace(/\\/g, '/');
  const uuid = value => typeof value === 'string' && /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(value);
  const digest = value => typeof value === 'string' && /^[0-9a-f]{64}$/.test(value);
  let available = false, retainedRetrySupported = false, activeId = '', busy = false, polling = false, poll, viewEpoch = 0, refreshEpoch = 0, shownIdentity = '', boundCheck = null;
  const records = new Map(), receivedTabs = new Map(), returnAttempts = new Map();
  let viewportFrame = 0, joinComposing = false;

  function fitViewport() {
    const modal = byId('modal'), viewport = window.visualViewport;
    if (!viewport || !modal || modal.classList.contains('hidden')) return;
    const { width, height, offsetTop, offsetLeft } = viewport;
    if (![width, height, offsetTop, offsetLeft].every(Number.isFinite) || width <= 0 || height <= 0) return;
    // WKWebView keeps the layout viewport behind the software keyboard. Fit
    // this overlay to the visible region without scrolling or moving focus.
    const bounds = { width, height, top: Math.max(0, offsetTop), left: Math.max(0, offsetLeft) };
    for (const [name, value] of Object.entries(bounds)) {
      const property = '--handoff-viewport-' + name, pixels = value + 'px';
      if (modal.style.getPropertyValue(property) !== pixels) modal.style.setProperty(property, pixels);
    }
  }
  function scheduleViewport() {
    if (viewportFrame || byId('modal')?.classList.contains('hidden')) return;
    viewportFrame = window.requestAnimationFrame(() => { viewportFrame = 0; fitViewport(); });
  }

  function tr(key, params = {}) {
    const full = 'mobileHandoff.' + key, translated = window.i18n?.t(full, params);
    const fallback = words[/^zh(?:-|$)/i.test(window.i18n?.currentLang || 'zh-CN') ? 'zh' : 'en'][key] || words.en.failed;
    return (translated && translated !== full ? translated : fallback).replace(/\{(\w+)\}/g, (all, name) => Object.hasOwn(params, name) ? String(params[name]) : all);
  }
  const failure = code => Object.assign(new Error(code), { code });
  function errorText(error) {
    const code = error?.code || '';
    const local = { sourceRequired: 'sourceRequired', reviewBlocked: 'reviewBlocked', assetsBlocked: 'assetsBlocked', busyBlocked: 'busyBlocked', recoveryFailed: 'recoveryFailed', changed: 'changed', tooLarge: 'tooLarge', copyRequired: 'copyRequired', unavailable: 'unavailable', comparisonRequired: 'comparisonRequired' };
    if (local[code]) return tr(local[code]);
    if (/invitation|invalid_id/.test(code)) return tr('invitationInvalid');
    if (/identity|confirmation_mismatch/.test(code)) return tr('identityChanged');
    if (/confirmation_required/.test(code)) return tr('comparisonRequired');
    if (/source_changed|document_not_open|document_type|document_conflict|document_operation/.test(code)) return tr('sourceChanged');
    if (/asset|resource/.test(code)) return tr('resourceDenied');
    if (/storage/.test(code)) return tr('storageFailed');
    if (/network/.test(code)) return tr('networkFailed');
    if (/size_limit/.test(code)) return tr('tooLarge');
    return tr('failed'); // Never expose server messages, paths, tokens or raw keys.
  }
  function notice(key, failed = false) {
    const el = byId('notice'); if (!el) return;
    el.textContent = key ? tr(key) : ''; el.classList.toggle('is-error', failed);
  }
  async function request(action, args = {}) {
    const response = await apiFetch('/api/mobile-handoff', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ action, ...args }), signal: AbortSignal.timeout(20000) });
    let data; try { data = await response.json(); } catch (_) { throw failure('handoff_protocol_invalid'); }
    if (!response.ok || data?.ok !== true) throw Object.assign(failure(typeof data?.error_code === 'string' ? data.error_code : 'handoff_protocol_invalid'), { transferId: uuid(data?.transfer_id) ? data.transfer_id : null });
    return data;
  }
  function invitation(value) {
    if (!value || value.protocol !== PROTOCOL || !uuid(value.transfer_id) || typeof value.host !== 'string' || !/^\d{1,3}(?:\.\d{1,3}){3}$/.test(value.host) || !Number.isInteger(value.port) || value.port < 1 || value.port > 65535 || typeof value.sender_public_key !== 'string' || !/^[A-Za-z0-9+/]{59}=$/.test(value.sender_public_key) || !digest(value.sender_fingerprint)) throw failure('handoff_invitation_invalid');
    const octets = value.host.split('.').map(Number);
    if (octets.some(n => n > 255) || !(octets[0] === 10 || octets[0] === 127 || octets[0] === 192 && octets[1] === 168 || octets[0] === 172 && octets[1] >= 16 && octets[1] <= 31)) throw failure('handoff_invitation_invalid');
    return Object.fromEntries(['protocol', 'transfer_id', 'host', 'port', 'sender_public_key', 'sender_fingerprint'].map(key => [key, value[key]]));
  }
  function encodeInvite(value) { return PREFIX + btoa(JSON.stringify(invitation(value))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''); }
  function decodeInvite(value) {
    try {
      if (typeof value !== 'string' || value.length > 4096 || !value.trim().startsWith(PREFIX)) throw 0;
      const encoded = value.trim().slice(PREFIX.length); if (!/^[A-Za-z0-9_-]+$/.test(encoded)) throw 0;
      return invitation(JSON.parse(atob(encoded.replace(/-/g, '+').replace(/_/g, '/'))));
    } catch (_) { throw failure('handoff_invitation_invalid'); }
  }
  function store(value) {
    if (value?.protocol !== PROTOCOL || !uuid(value.transfer_id) || !['sender', 'receiver'].includes(value.role) || typeof value.state !== 'string' || typeof value.local_confirmed !== 'boolean' || typeof value.peer_confirmed !== 'boolean' || value.retained !== true || !Array.isArray(value.pending_returns) || !Array.isArray(value.pending_sends) || !digest(value.identity_fingerprint) || typeof value.peer_fingerprint !== 'string' || value.peer_fingerprint && !digest(value.peer_fingerprint) || typeof value.verification_code !== 'string' || !/^[a-zA-Z0-9 -]{0,128}$/.test(value.verification_code)) throw failure('handoff_protocol_invalid');
    // Keep private local paths in memory only; rendering never serializes Status.
    if (value.pending_returns.some(item => !item || !uuid(item.return_id)) || value.pending_sends.some(item => !item || !uuid(item.return_id) || typeof item.acknowledged !== 'boolean')) throw failure('handoff_protocol_invalid');
    records.set(value.transfer_id, value); return value;
  }
  function statusText(row) {
    if (row.error_code) return tr('attention');
    return tr(({ waiting_peer: 'waiting', awaiting_confirmation: 'pairing', ready: 'ready', received: 'received', stopped: 'stopped', preparing: 'preparing', connecting: 'connecting' })[row.state] || 'attention');
  }
  function reviewUnsafe(tab) {
    const snapshot = window.ReadMDReview?.snapshot(tab);
    return Boolean(tab?._reviewRestorePending || tab?._recoveryReview && !snapshot || tab?._restoreUnavailable || tab?._renamePending || tab?._renameInFlight || snapshot?.recovery || snapshot?.save_intent || snapshot?.rename || snapshot?.status === 'needs_recovery' || snapshot?.status === 'rename_pending' || snapshot?.changes?.some(change => change.decision === 'pending' || change.decision === 'conflict' || change.conflict || change.taken_over));
  }
  function guardContent(tab, source = false) {
    if (!tab || source && (!tab.path || tab.isVirtual || !/\.(?:md|markdown|mdown|mkd|mdx|txt)$/i.test(tab.path) || !digest(tab.revision))) throw failure('sourceRequired');
    if (reviewUnsafe(tab)) throw failure('reviewBlocked');
    if (tab.webAssets?.length || current() === tab && state.webAssets?.length) throw failure('assetsBlocked');
    if (window.ReadMDAiHarness?.hasTask(tab) || window.ReadMDReview?.busy(tab) || window.ReadMDSession?.busy?.() || window.ReadMDSession?.restoring?.() || window.ReadMDLifecycle?.busy?.()) throw failure('busyBlocked');
  }
  async function freeze(tab, source) {
    guardContent(tab, source);
    if (!window.ReadMDRecovery?.flush || !window.ReadMDReview?.capture || !await window.ReadMDRecovery.flush()) throw failure('recoveryFailed');
    const stamp = await window.ReadMDReview.capture(tab); if (!stamp || current() !== tab) throw failure('changed');
    guardContent(tab, source);
    const text = contentOf(tab); if (typeof text !== 'string' || window.ReadMDReview.lf(text) !== stamp.content) throw failure('changed');
    if (new TextEncoder().encode(text).length > LIMIT) throw failure('tooLarge');
    return { tab, path: tab.path, revision: tab.revision, content: text, stamp: JSON.stringify(stamp) };
  }
  function freezeCurrent(frozen) {
    guardContent(frozen.tab, false);
    if (current() !== frozen.tab || frozen.tab.path !== frozen.path || frozen.tab.revision !== frozen.revision || contentOf(frozen.tab) !== frozen.content) throw failure('changed');
  }
  function ready(row) { return Boolean(row && row.state !== 'stopped' && !row.error_code && row.local_confirmed === true && row.peer_confirmed === true); }
  function render() {
    const modal = byId('modal'); if (!modal) return;
    modal.querySelectorAll('[data-handoff-text]').forEach(el => { el.textContent = tr(el.dataset.handoffText); });
    modal.querySelectorAll('[data-handoff-label]').forEach(el => { el.setAttribute('aria-label', tr(el.dataset.handoffLabel)); });
    const entry = document.getElementById('btn-mobile-handoff'); if (entry) { entry.title = tr('title'); entry.setAttribute('aria-label', tr('title')); const label = entry.querySelector('span'); if (label) label.textContent = tr('title'); }
    const list = byId('transfers'); list.replaceChildren();
    const empty = document.createElement('option'); empty.value = ''; empty.textContent = tr('none'); list.appendChild(empty);
    [...records.values()].forEach((row, index) => { const option = document.createElement('option'); option.value = row.transfer_id; option.textContent = tr('transfer', { number: index + 1, role: tr(row.role) }) + ' · ' + statusText(row); list.appendChild(option); });
    list.value = activeId; list.disabled = busy;
    const hasHistory = records.size > 0, row = records.get(activeId);
    byId('history').hidden = !hasHistory;
    byId('session').hidden = !row;
    byId('empty').hidden = !hasHistory || Boolean(row);
    byId('retained').hidden = !hasHistory;
    byId('create').disabled = busy || !available;
    byId('join').disabled = busy || !available || !byId('join-input').value.trim();
    byId('join').hidden = !byId('join-panel').open;
    byId('refresh').disabled = busy || !available;
    modal.setAttribute('aria-busy', String(busy));
    if (!row) return;
    byId('status').textContent = statusText(row);
    const binding = JSON.stringify([row.transfer_id, row.verification_code, row.peer_fingerprint]);
    if (binding !== shownIdentity) { shownIdentity = binding; byId('checked').checked = false; }
    boundCheck = { transfer_id: row.transfer_id, verification_code: row.verification_code, peer_fingerprint: row.peer_fingerprint };
    byId('comparison').hidden = !row.verification_code || !row.peer_fingerprint;
    byId('code').textContent = row.verification_code;
    byId('confirmation-status').textContent = tr(row.local_confirmed ? 'localYes' : 'localNo') + ' · ' + tr(row.peer_confirmed ? 'peerYes' : 'peerNo');
    byId('checked').disabled = busy || row.local_confirmed || row.state === 'stopped' || Boolean(row.error_code);
    byId('confirm').disabled = busy || !byId('checked').checked || row.local_confirmed || row.state === 'stopped' || Boolean(row.error_code) || !row.verification_code || !row.peer_fingerprint;
    byId('invitation-wrap').hidden = row.role !== 'sender';
    if (row.role === 'sender') { try { byId('invitation').value = encodeInvite(row.invitation); } catch (_) { byId('invitation').value = ''; } }
    byId('copy').disabled = busy || !byId('invitation').value || row.state === 'stopped' || row.listening === false;
    byId('receive').hidden = row.role !== 'receiver'; byId('receive').disabled = busy || !ready(row);
    byId('receive').textContent = tr(row.document ? 'openCopy' : 'receive');
    byId('return').hidden = row.role !== 'receiver'; byId('return').disabled = busy || !ready(row) || !row.document || receivedTabs.get(row.transfer_id) !== current();
    byId('stop').disabled = busy || row.state === 'stopped';
    byId('resume').hidden = row.role !== 'sender'; byId('resume').disabled = busy || row.state !== 'stopped' && row.listening !== false;
    byId('pending').textContent = row.receive_pending ? tr('receivePending') : row.pending_sends.length ? tr('returnRetained', { number: row.pending_sends.length }) : '';
    const sends = byId('sends'); sends.replaceChildren();
    [...row.pending_sends].sort((a, b) => a.return_id.localeCompare(b.return_id)).forEach((item, index) => {
      const line = document.createElement('p');
      if (item.acknowledged) line.textContent = tr('acknowledged', { number: index + 1 });
      else if (retainedRetrySupported) {
        const button = document.createElement('button'); button.className = 'tb-btn'; button.type = 'button'; button.textContent = tr('retry', { number: index + 1 });
        button.disabled = busy || row.role !== 'receiver' || row.state === 'stopped' || !row.local_confirmed || !row.peer_confirmed;
        button.addEventListener('click', () => retryRetained(row.transfer_id, item.return_id)); line.appendChild(button);
      } else line.textContent = tr('retryUnavailable');
      sends.appendChild(line);
    });
    byId('sends-wrap').hidden = !row.pending_sends.length;
    const returns = byId('returns'); returns.replaceChildren();
    row.pending_returns.forEach((item, index) => {
      const line = document.createElement('p');
      if (item.pending_review === true && item.completion_pending === false && typeof item.path === 'string' && uuid(item.return_id)) {
        const button = document.createElement('button'); button.className = 'tb-btn'; button.type = 'button'; button.textContent = tr('openReturn', { number: index + 1 }); button.disabled = busy;
        button.addEventListener('click', () => run(() => openCopy(item.path, null, item.return_id))); line.appendChild(button);
      } else line.textContent = tr('returnPending');
      returns.appendChild(line);
    });
    byId('returns-wrap').hidden = !row.pending_returns.length;
  }
  async function run(work) {
    if (busy || !available) return false;
    busy = true; ++refreshEpoch; notice(''); render();
    try { return await work(); }
    catch (error) {
      if (error.transferId) { activeId = error.transferId; try { store(await request('status', { transfer_id: activeId })); } catch (_) {} }
      byId('notice').textContent = errorText(error); byId('notice').classList.add('is-error'); return false;
    } finally { busy = false; render(); }
  }
  async function refresh() {
    const id = activeId, epoch = ++refreshEpoch;
    const data = await request('status', id ? { transfer_id: id } : {});
    if (epoch !== refreshEpoch || id !== activeId) return false;
    if (id) { if (data.transfer_id !== id) throw failure('handoff_protocol_invalid'); store(data); }
    else { if (!Array.isArray(data.transfers)) throw failure('handoff_protocol_invalid'); data.transfers.forEach(store); }
    render(); return true;
  }
  async function probe() {
    try {
      const info = await request('info');
      available = info.protocol === PROTOCOL && digest(info.identity_fingerprint) && Boolean(window.ReadMDRecovery?.flush && window.ReadMDReview?.capture && window.crypto?.getRandomValues);
      retainedRetrySupported = available && info.retained_return_retry === true;
    } catch (_) { available = false; retainedRetrySupported = false; }
    const entry = document.getElementById('btn-mobile-handoff'); if (entry) { entry.hidden = !available; entry.classList.toggle('hidden', !available); }
    render(); return available;
  }
  async function open() {
    if (!await probe()) return false;
    ++viewEpoch; window.ReadMDModal.open('handoff-modal');
    fitViewport();
    await run(refresh); clearInterval(poll);
    poll = setInterval(() => {
      if (busy || polling || byId('modal').classList.contains('hidden')) return;
      polling = true;
      void refresh().catch(() => {}).finally(() => { polling = false; });
    }, 3000);
    return true;
  }
  function close() {
    ++viewEpoch; ++refreshEpoch; clearInterval(poll);
    if (viewportFrame) { window.cancelAnimationFrame(viewportFrame); viewportFrame = 0; }
    window.ReadMDModal.close('handoff-modal');
  }
  const create = () => run(async () => {
    const frozen = await freeze(current(), true); freezeCurrent(frozen);
    const row = store(await request('create', { path: frozen.path, content: frozen.content, base_revision: frozen.revision })); activeId = row.transfer_id;
    // Sending a snapshot never clears dirty/review flags or changes its source.
    return true;
  });
  function showJoinedComparison(attempt) {
    const input = byId('join-input'), comparison = byId('comparison'), row = records.get(activeId);
    if (!attempt.clicked || joinComposing || attempt.viewEpoch !== viewEpoch || input.value !== attempt.value || byId('modal').classList.contains('hidden') ||
        activeId !== attempt.transferId || row?.role !== 'receiver' || row.error_code || row.state === 'stopped' || comparison.hidden) return;
    const focus = document.activeElement;
    if (focus && focus !== document.body && focus !== byId('modal') && focus !== byId('join')) return;
    // Show the acknowledged code without selecting or approving it. A user
    // who resumed editing or moved to another control keeps that interaction.
    byId('join-panel').open = false; render();
    comparison.focus({ preventScroll: true });
    comparison.scrollIntoView({ block: 'start', inline: 'nearest', behavior: 'auto' });
  }
  const join = async event => {
    if (busy || !available || joinComposing || event?.isComposing) return false;
    const input = byId('join-input'), attempt = { value: input.value, viewEpoch, transferId: '',
      clicked: event?.type === 'click' && event.isTrusted === true && event.currentTarget === byId('join') };
    // Dismiss within the actual click gesture, before rendering busy state or
    // awaiting a connection. The invitation stays intact even when it fails.
    if (attempt.clicked) {
      input.blur();
      // Keep focus inside the dialog on a non-editing target. Otherwise the
      // modal manager can refocus the invitation when busy controls change.
      byId('modal').focus({ preventScroll: true });
    }
    const joined = await run(async () => {
      const row = store(await request('join', { invitation: decodeInvite(attempt.value) })); activeId = row.transfer_id;
      attempt.transferId = row.transfer_id;
      return true;
    });
    if (joined) showJoinedComparison(attempt);
    return joined;
  };
  const confirm = () => run(async () => {
    const shown = boundCheck && { ...boundCheck };
    if (!shown || !byId('checked').checked) throw failure('comparisonRequired');
    const latest = store(await request('status', { transfer_id: shown.transfer_id }));
    if (latest.peer_fingerprint !== shown.peer_fingerprint || latest.verification_code !== shown.verification_code || latest.state === 'stopped') throw failure('changed');
    store(await request('confirm', shown)); return true;
  });
  async function openCopy(path, transferId, returnId) {
    if (typeof path !== 'string' || !path || !await window.ReadMDRecovery.flush()) throw failure('recoveryFailed');
    const existing = state.tabs.find(tab => samePath(tab.path, path));
    if (existing) { if (current() !== existing) await switchTab(existing.id); }
    else await openDocumentPath(path, { browserCopy: true });
    const tab = current(); if (!tab || !samePath(tab.path, path)) throw failure('changed');
    if (transferId) receivedTabs.set(transferId, tab);
    if (returnId) tab._mobileHandoffCandidate = { returnId, pendingReview: true };
    close(); return true;
  }
  const receive = () => run(async () => {
    const row = records.get(activeId), epoch = viewEpoch; if (!ready(row) || row.role !== 'receiver') throw failure('comparisonRequired');
    const received = row.document ? row : store(await request('receive', { transfer_id: row.transfer_id }));
    if (!received.document || typeof received.document.path !== 'string') throw failure('handoff_document_invalid');
    if (epoch !== viewEpoch || activeId !== received.transfer_id || byId('modal').classList.contains('hidden')) return true;
    return openCopy(received.document.path, received.transfer_id);
  });
  function nextId() {
    if (window.crypto.randomUUID) return window.crypto.randomUUID();
    const bytes = window.crypto.getRandomValues(new Uint8Array(16)); bytes[6] = bytes[6] & 15 | 64; bytes[8] = bytes[8] & 63 | 128;
    const s = Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join(''); return `${s.slice(0, 8)}-${s.slice(8, 12)}-${s.slice(12, 16)}-${s.slice(16, 20)}-${s.slice(20)}`;
  }
  const returnDraft = () => run(async () => {
    const row = records.get(activeId), tab = current();
    if (!ready(row) || row.role !== 'receiver' || !row.document || receivedTabs.get(row.transfer_id) !== tab || !samePath(tab?.path, row.document.path)) throw failure('copyRequired');
    const frozen = await freeze(tab, false); freezeCurrent(frozen);
    let attempt = returnAttempts.get(row.transfer_id);
    if (!attempt || attempt.content !== frozen.content || attempt.tab !== tab) { attempt = { id: nextId(), content: frozen.content, tab }; returnAttempts.set(row.transfer_id, attempt); }
    const data = await request('return', { transfer_id: row.transfer_id, content: attempt.content, return_id: attempt.id });
    verifyReturnReceipt(data, row.transfer_id, attempt.id);
    notice('returnSent'); return true;
  });
  function verifyReturnReceipt(data, transferId, returnId) {
    if (data.transfer_id !== transferId || data.retained !== true || data.receipt?.return_id !== returnId || data.receipt.persisted !== true || data.receipt.pending_review !== true || !digest(data.receipt.receipt)) throw failure('handoff_receipt_invalid');
  }
  const retryRetained = (transferId, returnId) => run(async () => {
    const row = records.get(transferId), pending = row?.pending_sends.find(item => item.return_id === returnId && !item.acknowledged);
    if (!retainedRetrySupported || !pending || activeId !== transferId || row.role !== 'receiver' || row.state === 'stopped' || !row.local_confirmed || !row.peer_confirmed) throw failure('comparisonRequired');
    if (!await window.ReadMDRecovery.flush()) throw failure('recoveryFailed');
    // No current content, file path, decoding or new ID participates in replay.
    const data = await request('return', { transfer_id: transferId, return_id: returnId });
    verifyReturnReceipt(data, transferId, returnId);
    pending.acknowledged = true;
    notice('returnSent'); return true;
  });
  const stop = () => run(async () => { if (!records.has(activeId)) return false; store(await request('stop', { transfer_id: activeId })); return true; });
  const resume = () => run(async () => { const row = records.get(activeId); if (row?.role !== 'sender') return false; store(await request('resume', { transfer_id: activeId })); return true; });
  async function copyInvitation() {
    const value = byId('invitation').value; if (!value) return;
    try { if (typeof copyText === 'function') await copyText(value); else await navigator.clipboard.writeText(value); notice('copied'); }
    catch (_) { byId('invitation').focus(); byId('invitation').select(); notice('copyManual'); }
  }
  function bind() {
    if (!byId('modal')) return;
    document.getElementById('btn-mobile-handoff')?.addEventListener('click', open);
    for (const [id, fn] of Object.entries({ close, create, join, confirm, receive, return: returnDraft, stop, resume, copy: copyInvitation, refresh: () => run(refresh) })) byId(id)?.addEventListener('click', fn);
    byId('checked').addEventListener('change', render);
    const input = byId('join-input');
    input.addEventListener('input', event => { if (typeof event.isComposing === 'boolean') joinComposing = event.isComposing; render(); });
    input.addEventListener('compositionstart', () => { joinComposing = true; });
    input.addEventListener('compositionend', () => { joinComposing = false; });
    byId('join-panel').addEventListener('toggle', render);
    byId('transfers').addEventListener('change', () => { activeId = byId('transfers').value; ++viewEpoch; notice(''); render(); if (activeId) void run(refresh); });
    window.visualViewport?.addEventListener('resize', scheduleViewport, { passive: true });
    window.visualViewport?.addEventListener('scroll', scheduleViewport, { passive: true });
    window.addEventListener('resize', scheduleViewport, { passive: true });
    render(); void probe();
  }
  window.addEventListener('readmd:language-changed', render);
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', bind); else bind();
  return { open, close, probe, create, join, confirm, receive, returnDraft, stop, resume, refresh: () => run(refresh) };
})();
