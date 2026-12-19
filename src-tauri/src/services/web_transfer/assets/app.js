(() => {
  'use strict';

  const CHUNK_SIZE = 2 * 1024 * 1024;
  const isZh = (navigator.language || '').toLowerCase().startsWith('zh');

  const I18N = isZh
    ? {
        title: 'Rayload Web 文件互传',
        subtitle: '局域网临时文件收发',
        security: '提示：局域网 HTTP 传输链路未加密，请仅在可信 Wi-Fi 中使用，勿传输敏感凭据。',
        authTitle: '输入 8 位配对码',
        authDesc: '在 Rayload「Web 互传」页面查看配对码或直接扫描二维码。',
        codePlaceholder: '8 位配对码',
        connect: '连接',
        logout: '退出会话',
        invalidCode: '配对码无效或已过期，请刷新后重试。',
        rateLimited: '失败次数过多，请稍后再试。',
        uploadTitle: '发送到设备（WebTransfer 目录）',
        pickFiles: '选择文件',
        dropHint: '拖拽文件到此处，或点击右上角“选择文件”加入上传队列',
        filesTitle: '可从设备下载的文件',
        refresh: '刷新',
        noFiles: '暂无可下载文件。',
        download: '下载',
        pause: '暂停',
        resume: '继续',
        retry: '重试',
        cancel: '取消',
        sourceTask: '已完成任务',
        sourceReceived: 'WebTransfer',
        statusQueued: '排队中',
        statusUploading: '上传中',
        statusPaused: '已暂停',
        statusDone: '已完成',
        statusError: '失败',
        sessionExpired: '会话已过期，请重新输入配对码。',
      }
    : {
        title: 'Rayload Web Transfer',
        subtitle: 'Temporary LAN file transfer',
        security: 'Note: Local HTTP transfer is unencrypted. Use only on trusted Wi-Fi and avoid sensitive credentials.',
        authTitle: 'Enter 8-character pairing code',
        authDesc: 'Find the pairing code on the Rayload Web Transfer page or scan its QR code.',
        codePlaceholder: '8-char code',
        connect: 'Connect',
        logout: 'Sign out',
        invalidCode: 'Invalid or expired pairing code.',
        rateLimited: 'Too many failed attempts. Please wait a moment.',
        uploadTitle: 'Send to device (WebTransfer folder)',
        pickFiles: 'Choose files',
        dropHint: 'Drag files here or click "Choose files" to queue uploads',
        filesTitle: 'Available on device',
        refresh: 'Refresh',
        noFiles: 'No downloadable files available.',
        download: 'Download',
        pause: 'Pause',
        resume: 'Resume',
        retry: 'Retry',
        cancel: 'Cancel',
        sourceTask: 'Completed task',
        sourceReceived: 'WebTransfer',
        statusQueued: 'Queued',
        statusUploading: 'Uploading',
        statusPaused: 'Paused',
        statusDone: 'Done',
        statusError: 'Failed',
        sessionExpired: 'Session expired. Enter a new pairing code.',
      };

  const $ = (id) => document.getElementById(id);
  const authView = $('auth-view');
  const workspaceView = $('workspace-view');
  const logoutBtn = $('logout-btn');
  const authForm = $('auth-form');
  const codeInput = $('code-input');
  const authError = $('auth-error');
  const fileInput = $('file-input');
  const dropZone = $('drop-zone');
  const uploadList = $('upload-list');
  const filesList = $('files-list');
  const filesEmpty = $('files-empty');
  const refreshFilesBtn = $('refresh-files-btn');

  $('app-title').textContent = I18N.title;
  $('app-subtitle').textContent = I18N.subtitle;
  $('security-banner').textContent = I18N.security;
  $('auth-title').textContent = I18N.authTitle;
  $('auth-desc').textContent = I18N.authDesc;
  codeInput.placeholder = I18N.codePlaceholder;
  $('auth-submit').textContent = I18N.connect;
  logoutBtn.textContent = I18N.logout;
  $('upload-title').textContent = I18N.uploadTitle;
  $('pick-files-label').textContent = I18N.pickFiles;
  dropZone.textContent = I18N.dropHint;
  $('files-title').textContent = I18N.filesTitle;
  refreshFilesBtn.textContent = I18N.refresh;
  filesEmpty.textContent = I18N.noFiles;

  const uploads = [];
  let uploadingLoopActive = false;

  function formatSize(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
    let index = 0;
    let value = bytes;
    while (value >= 1024 && index < units.length - 1) {
      value /= 1024;
      index += 1;
    }
    return `${value.toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
  }

  function apiFetch(url, options = {}) {
    const headers = Object.assign({}, options.headers || {}, {
      'X-Rayload-Web': '1',
    });
    return fetch(url, Object.assign({}, options, { headers, credentials: 'same-origin' }));
  }

  function showAuth(message) {
    workspaceView.classList.add('hidden');
    logoutBtn.classList.add('hidden');
    authView.classList.remove('hidden');
    if (message) {
      authError.textContent = message;
      authError.classList.remove('hidden');
    } else {
      authError.classList.add('hidden');
    }
  }

  function showWorkspace() {
    authError.classList.add('hidden');
    authView.classList.add('hidden');
    workspaceView.classList.remove('hidden');
    logoutBtn.classList.remove('hidden');
  }

  async function submitPairingCode(rawCode) {
    const code = String(rawCode || '').trim().toUpperCase();
    if (!code) return;
    authError.classList.add('hidden');
    const res = await apiFetch('/api/v1/web/session', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code }),
    });
    if (res.status === 429) {
      showAuth(I18N.rateLimited);
      return;
    }
    if (!res.ok) {
      showAuth(I18N.invalidCode);
      return;
    }
    codeInput.value = '';
    showWorkspace();
    await loadFiles();
  }

  async function loadFiles() {
    const res = await apiFetch('/api/v1/web/files');
    if (res.status === 401) {
      showAuth(I18N.sessionExpired);
      return;
    }
    if (!res.ok) return;
    const data = await res.json();
    const files = Array.isArray(data.files) ? data.files : [];
    renderFiles(files);
  }

  function renderFiles(files) {
    filesList.innerHTML = '';
    filesEmpty.classList.toggle('hidden', files.length > 0);
    for (const file of files) {
      const li = document.createElement('li');
      li.className = 'item-row';

      const meta = document.createElement('div');
      meta.className = 'item-meta';
      const name = document.createElement('div');
      name.className = 'item-name';
      name.textContent = file.name;
      name.title = file.name;
      const sub = document.createElement('div');
      sub.className = 'item-sub';
      const sizeSpan = document.createElement('span');
      sizeSpan.textContent = formatSize(file.size);
      const badge = document.createElement('span');
      badge.className = 'badge';
      badge.textContent = file.source === 'task' ? I18N.sourceTask : I18N.sourceReceived;
      sub.append(sizeSpan, badge);
      meta.append(name, sub);

      const actions = document.createElement('div');
      actions.className = 'item-actions';
      const link = document.createElement('a');
      link.className = 'btn btn--primary btn--sm';
      link.href = `/api/v1/web/files/${encodeURIComponent(file.id)}`;
      link.setAttribute('download', file.name);
      link.textContent = I18N.download;
      actions.append(link);

      li.append(meta, actions);
      filesList.append(li);
    }
  }

  function renderUploads() {
    uploadList.innerHTML = '';
    for (const item of uploads) {
      const li = document.createElement('li');
      li.className = 'item-row';

      const meta = document.createElement('div');
      meta.className = 'item-meta';
      const name = document.createElement('div');
      name.className = 'item-name';
      name.textContent = item.file.name;
      const pct = item.file.size > 0 ? Math.min(100, Math.round((item.offset / item.file.size) * 100)) : 100;
      const sub = document.createElement('div');
      sub.className = 'item-sub';
      const statusText = {
        queued: I18N.statusQueued,
        uploading: I18N.statusUploading,
        paused: I18N.statusPaused,
        done: I18N.statusDone,
        error: item.error || I18N.statusError,
      }[item.state];
      sub.textContent = `${statusText} · ${formatSize(item.offset)} / ${formatSize(item.file.size)} (${pct}%)`;

      const track = document.createElement('div');
      track.className = 'progress-track';
      const fill = document.createElement('div');
      fill.className = 'progress-fill';
      fill.style.width = `${pct}%`;
      track.append(fill);

      meta.append(name, sub, track);

      const actions = document.createElement('div');
      actions.className = 'item-actions';
      if (item.state === 'uploading' || item.state === 'queued') {
        const pauseBtn = document.createElement('button');
        pauseBtn.type = 'button';
        pauseBtn.className = 'btn btn--sm';
        pauseBtn.textContent = I18N.pause;
        pauseBtn.onclick = () => {
          item.state = 'paused';
          item.controller?.abort();
          renderUploads();
        };
        actions.append(pauseBtn);
      } else if (item.state === 'paused' || item.state === 'error') {
        const resumeBtn = document.createElement('button');
        resumeBtn.type = 'button';
        resumeBtn.className = 'btn btn--primary btn--sm';
        resumeBtn.textContent = item.state === 'error' ? I18N.retry : I18N.resume;
        resumeBtn.onclick = () => {
          item.state = 'queued';
          item.error = '';
          renderUploads();
          void processQueue();
        };
        actions.append(resumeBtn);
      }

      if (item.state !== 'done') {
        const cancelBtn = document.createElement('button');
        cancelBtn.type = 'button';
        cancelBtn.className = 'btn btn--ghost btn--sm';
        cancelBtn.textContent = I18N.cancel;
        cancelBtn.onclick = async () => {
          item.controller?.abort();
          if (item.uploadId) {
            await apiFetch(`/api/v1/web/uploads/${encodeURIComponent(item.uploadId)}`, {
              method: 'DELETE',
            }).catch(() => {});
          }
          const idx = uploads.indexOf(item);
          if (idx >= 0) uploads.splice(idx, 1);
          renderUploads();
        };
        actions.append(cancelBtn);
      }

      li.append(meta, actions);
      uploadList.append(li);
    }
  }

  function queueFiles(fileList) {
    for (const file of Array.from(fileList || [])) {
      uploads.push({
        file,
        uploadId: null,
        offset: 0,
        state: 'queued',
        error: '',
        controller: null,
      });
    }
    renderUploads();
    void processQueue();
  }

  async function processQueue() {
    if (uploadingLoopActive) return;
    uploadingLoopActive = true;
    try {
      while (true) {
        const next = uploads.find((item) => item.state === 'queued');
        if (!next) break;
        await uploadSingle(next);
      }
    } finally {
      uploadingLoopActive = false;
    }
  }

  async function uploadSingle(item) {
    item.state = 'uploading';
    item.error = '';
    renderUploads();
    try {
      if (!item.uploadId) {
        const createRes = await apiFetch('/api/v1/web/uploads', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ name: item.file.name, totalSize: item.file.size }),
        });
        if (createRes.status === 401) {
          item.state = 'paused';
          showAuth(I18N.sessionExpired);
          return;
        }
        if (!createRes.ok) {
          const err = await createRes.json().catch(() => ({}));
          throw new Error(err.error || `HTTP ${createRes.status}`);
        }
        const created = await createRes.json();
        item.uploadId = created.id;
        item.offset = created.offset || 0;
      }

      while (item.offset < item.file.size) {
        if (item.state !== 'uploading') return;
        const slice = item.file.slice(item.offset, Math.min(item.file.size, item.offset + CHUNK_SIZE));
        const controller = new AbortController();
        item.controller = controller;
        const putRes = await apiFetch(`/api/v1/web/uploads/${encodeURIComponent(item.uploadId)}`, {
          method: 'PUT',
          headers: {
            'Content-Type': 'application/octet-stream',
            'X-Offset': String(item.offset),
          },
          body: slice,
          signal: controller.signal,
        });
        item.controller = null;
        if (putRes.status === 401) {
          item.state = 'paused';
          showAuth(I18N.sessionExpired);
          return;
        }
        if (putRes.status === 409) {
          const conflict = await putRes.json().catch(() => ({}));
          if (typeof conflict.offset === 'number') {
            item.offset = conflict.offset;
            renderUploads();
            continue;
          }
        }
        if (!putRes.ok) {
          const err = await putRes.json().catch(() => ({}));
          throw new Error(err.error || `HTTP ${putRes.status}`);
        }
        const updated = await putRes.json();
        item.offset = updated.offset;
        renderUploads();
      }

      const completeRes = await apiFetch(
        `/api/v1/web/uploads/${encodeURIComponent(item.uploadId)}/complete`,
        { method: 'POST' },
      );
      if (completeRes.status === 401) {
        item.state = 'paused';
        showAuth(I18N.sessionExpired);
        return;
      }
      if (!completeRes.ok) {
        const err = await completeRes.json().catch(() => ({}));
        throw new Error(err.error || `HTTP ${completeRes.status}`);
      }
      item.state = 'done';
      renderUploads();
      await loadFiles();
    } catch (error) {
      if (item.state === 'paused') return;
      item.state = 'error';
      item.error = error instanceof Error ? error.message : String(error);
      renderUploads();
    }
  }

  authForm.addEventListener('submit', (event) => {
    event.preventDefault();
    void submitPairingCode(codeInput.value);
  });

  logoutBtn.addEventListener('click', () => {
    void apiFetch('/api/v1/web/session', { method: 'DELETE' }).finally(() => {
      showAuth('');
    });
  });

  fileInput.addEventListener('change', () => {
    queueFiles(fileInput.files);
    fileInput.value = '';
  });

  dropZone.addEventListener('dragover', (event) => {
    event.preventDefault();
    dropZone.classList.add('active');
  });
  dropZone.addEventListener('dragleave', () => dropZone.classList.remove('active'));
  dropZone.addEventListener('drop', (event) => {
    event.preventDefault();
    dropZone.classList.remove('active');
    queueFiles(event.dataTransfer?.files);
  });

  refreshFilesBtn.addEventListener('click', () => void loadFiles());

  async function init() {
    const hash = window.location.hash || '';
    const match = hash.match(/code=([A-Za-z0-9]+)/i);
    if (match && match[1]) {
      history.replaceState(null, '', window.location.pathname + window.location.search);
      await submitPairingCode(match[1]);
      return;
    }
    const probe = await apiFetch('/api/v1/web/files');
    if (probe.ok) {
      const data = await probe.json();
      showWorkspace();
      renderFiles(Array.isArray(data.files) ? data.files : []);
    } else {
      showAuth('');
    }
  }

  void init();
})();
