(function () {
  if (window.Android) { return; }
  function call(name, args) {
    try {
      var raw = window.prompt('__xycl__' + JSON.stringify({ m: name, a: args }), '');
      if (raw === null || raw === '') { return null; }
      var res = JSON.parse(raw);
      if (res && res.e) { console.error('[XYCL] ' + name + ' failed: ' + res.e); return null; }
      return (res && Object.prototype.hasOwnProperty.call(res, 'v')) ? res.v : null;
    } catch (err) { console.error('[XYCL] ' + name + ' bridge error: ' + err); return null; }
  }
  var post = function (name, args) {
    try {
      if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.xycl) {
        window.webkit.messageHandlers.xycl.postMessage({ m: name, a: args });
        return true;
      }
    } catch (e) {}
    return false;
  };
  var xyPending = {}, xySeq = 0;
  window.__xyFetchDone = function (id, status, text) {
    var cb = xyPending[id];
    if (!cb) { return; }
    delete xyPending[id];
    try { cb(text, status); } catch (e) { console.error('[XYCL] fetch callback error: ' + e); }
  };
  function httpGet(url, cb) {
    var id = ++xySeq;
    xyPending[id] = cb;
    if (post('__fetchAsync', [url, id])) { return; }
    delete xyPending[id];
    window.setTimeout(function () {
      var t = '';
      try { t = call('fetchText', [url]); } catch (e) { t = ''; }
      cb(typeof t === 'string' ? t : '', (typeof t === 'string' && t.length) ? 200 : 0);
    }, 0);
  }
  window.Android = new Proxy({}, { get: function (t, key) {
    if (typeof key !== 'string') { return undefined; }
    return function () { return call(key, Array.prototype.slice.call(arguments)); };
  }});

  (function () {
    var mem = {};
    try { var seed = call('__storage_load', []); if (seed && typeof seed === 'object') { mem = seed; } } catch (e) {}
    var shim = {
      getItem: function (k) { k = String(k); return Object.prototype.hasOwnProperty.call(mem, k) ? mem[k] : null; },
      setItem: function (k, v) { k = String(k); mem[k] = String(v); if (!post('__storage_set', [k, mem[k]])) { call('__storage_set', [k, mem[k]]); } },
      removeItem: function (k) { k = String(k); delete mem[k]; if (!post('__storage_del', [k])) { call('__storage_del', [k]); } },
      clear: function () { mem = {}; if (!post('__storage_clear', [])) { call('__storage_clear', []); } },
      key: function (i) { return Object.keys(mem)[i] || null; }
    };
    Object.defineProperty(shim, 'length', { get: function () { return Object.keys(mem).length; } });
    try { Object.defineProperty(window, 'localStorage', { value: shim, configurable: true, writable: false }); }
    catch (e) { window.__xyStorage = shim; }
    window.__xyLocalStorage = shim;
  })();

  (function () {
    var NativeXHR = window.XMLHttpRequest;
    window.__xyNativeFetch = window.fetch ? window.fetch.bind(window) : null;
    function XYHttp() { this._rs = 0; this._status = 0; this._text = ''; this._x = null; this.onload = null; this.onerror = null; this.onprogress = null; this.onreadystatechange = null; this.withCredentials = false; this.timeout = 0; }
    Object.defineProperty(XYHttp.prototype, 'readyState', { get: function () { return this._x ? this._x.readyState : this._rs; } });
    Object.defineProperty(XYHttp.prototype, 'status', { get: function () { return this._x ? this._x.status : this._status; } });
    Object.defineProperty(XYHttp.prototype, 'responseText', { get: function () { return this._x ? this._x.responseText : this._text; } });
    Object.defineProperty(XYHttp.prototype, 'response', { get: function () { return this._x ? this._x.response : this._text; } });
    Object.defineProperty(XYHttp.prototype, 'responseURL', { get: function () { return this._x ? this._x.responseURL : this._url; } });
    XYHttp.prototype.open = function (m, u) {
      this._url = String(u);
      this._method = (m || 'GET').toString().toUpperCase();
      this._direct = !(/^https?:/i.test(this._url) && this._method === 'GET');
      if (this._direct) {
        this._x = new NativeXHR();
        this._x.open(m, u, true);
        var self = this;
        this._x.onload = function () { if (self.onload) self.onload(); };
        this._x.onerror = function () { if (self.onerror) self.onerror(); };
        this._x.onprogress = function (e) { if (self.onprogress) self.onprogress(e); };
        this._x.onreadystatechange = function () { if (self.onreadystatechange) self.onreadystatechange(); };
      }
    };
    XYHttp.prototype.setRequestHeader = function (k, v) { if (this._x) this._x.setRequestHeader(k, v); };
    XYHttp.prototype.getAllResponseHeaders = function () { return this._x ? this._x.getAllResponseHeaders() : ''; };
    XYHttp.prototype.abort = function () { if (this._x) this._x.abort(); this._aborted = true; };
    XYHttp.prototype.send = function (body) {
      if (this._direct) { if (this._x) this._x.send(body); return; }
      var self = this;
      self._rs = 2;
      try { if (self.onreadystatechange) self.onreadystatechange(); } catch (e) {}
      httpGet(self._url, function (text, status) {
        if (self._aborted) { return; }
        self._text = (typeof text === 'string') ? text : '';
        self._status = status ? status : (self._text.length ? 200 : 0);
        self._rs = 4;
        try { if (self.onreadystatechange) self.onreadystatechange(); } catch (e) {}
        try {
          if (self._status >= 200 && self._status < 300 && self._text.length) { if (self.onload) self.onload(); }
          else if (self.onerror) self.onerror();
        } catch (e) {}
      });
    };
    window.XMLHttpRequest = XYHttp;
    window.fetch = function (input, init) {
      var url = String(input && input.url ? input.url : input);
      var method = (init && init.method) ? String(init.method).toUpperCase() : 'GET';
      if (!/^https?:/i.test(url) || method !== 'GET') {
        var nativeFetch = window.__xyNativeFetch;
        if (nativeFetch) return nativeFetch(input, init);
        return Promise.reject(new Error('fetch not supported for ' + url));
      }
      return new Promise(function (resolve, reject) {
        httpGet(url, function (text, status) {
          if (!status || status < 200 || status >= 300) { reject(new Error('HTTP ' + status)); return; }
          var t = (typeof text === 'string') ? text : '';
          resolve({ ok: true, status: status, url: url, text: function () { return Promise.resolve(t); },
                    json: function () { return Promise.resolve(JSON.parse(t)); } });
        });
      });
    };
  })();
  document.addEventListener('contextmenu', function (e) { e.preventDefault(); });
})();