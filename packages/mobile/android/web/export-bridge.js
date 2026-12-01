(function (token) {
  'use strict';
  if (window !== window.top || typeof token !== 'string') return;
  const MAX_BYTES = 32 * 1024 * 1024, CHUNK_BYTES = 32 * 1024;
  const pending = new Map();
  let port = null, seq = 0, busy = false;
  let resolveReady, rejectReady;
  const ready = new Promise((resolve, reject) => { resolveReady = resolve; rejectReady = reject; });
  // No unhandled rejection when the page leaves before its first Save As.
  ready.catch(() => {});
  const readyTimer = setTimeout(() => rejectReady(new Error('系统保存连接未就绪')), 10000);
  function attach(event) {
    if (event.data !== 'readmd-export:' + token || port || event.ports?.length !== 1) return;
    port = event.ports[0];
    window.removeEventListener('message', attach);
    port.onmessage = event => {
      let response;
      try { response = JSON.parse(event.data); } catch (_) { return; }
      if (response.nonce !== token || typeof response.request !== 'string') return;
      const task = pending.get(response.request);
      if (!task) return;
      pending.delete(response.request); clearTimeout(task.timer);
      response.error ? task.reject(new Error(response.error)) : task.resolve(response.result);
    };
    port.start(); clearTimeout(readyTimer); resolveReady();
  }
  window.addEventListener('message', attach);
  function request(action, values, timeout = 30000) {
    return new Promise((resolve, reject) => {
      const id = String(++seq);
      const timer = setTimeout(() => {
        pending.delete(id); reject(new Error('系统保存没有响应，请重试'));
      }, timeout);
      pending.set(id, { resolve, reject, timer });
      try { port.postMessage(JSON.stringify({ nonce: token, request: id, action, ...values })); }
      catch (_) { pending.delete(id); clearTimeout(timer); reject(new Error('系统保存连接已关闭')); }
    });
  }
  window.ReadMDNativeDocumentOrigin = async function (path) {
    if (typeof path !== 'string' || !path || path.length > 32768 || path.includes('\0')) return false;
    await ready;
    const result = await request('origin', { path });
    return result?.copy === true;
  };
  window.dispatchEvent?.(new Event('readmd:android-origin-ready'));
  window.ReadMDNativeSaveDocument = async function (blob, name) {
    if (!(blob instanceof Blob)) throw new Error('另存数据无效');
    if (blob.size > MAX_BYTES) throw new Error('文件超过 32 MiB 另存上限');
    if (busy) throw new Error('已有文件保存任务');
    busy = true;
    let transfer = null;
    try {
      await ready;
      const opened = await request('begin', { name: String(name), size: blob.size });
      transfer = opened.transfer;
      let index = 0;
      for (let offset = 0; offset < blob.size; offset += CHUNK_BYTES) {
        const bytes = new Uint8Array(await blob.slice(offset, offset + CHUNK_BYTES).arrayBuffer());
        let binary = '';
        for (let at = 0; at < bytes.length; at += 4096) binary += String.fromCharCode(...bytes.subarray(at, at + 4096));
        await request('chunk', { transfer, index: index++, data: btoa(binary) });
      }
      // Native owns the picker lifetime. It answers only after cancellation or output close.
      const result = await request('save', { transfer, chunks: index }, 30 * 60 * 1000);
      transfer = null;
      return result;
    } finally {
      if (transfer && port) {
        try { port.postMessage(JSON.stringify({ nonce: token, request: String(++seq), action: 'cancel', transfer })); } catch (_) {}
      }
      busy = false;
    }
  };
  window.addEventListener('pagehide', () => {
    clearTimeout(readyTimer); rejectReady(new Error('页面已关闭'));
    window.removeEventListener('message', attach);
    for (const task of pending.values()) { clearTimeout(task.timer); task.reject(new Error('页面已关闭')); }
    pending.clear();
    if (port) { port.close(); port = null; }
  }, { once: true });
})
