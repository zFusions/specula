(function () {
  if (window.__SPECULA_LEGACY_PURGE__) return;
  var root = document.getElementById("root");
  if (!root) return;
  var obs = new MutationObserver(function () {
    if (document.querySelector(".app-toolbar, .titlebar")) {
      window.__SPECULA_LEGACY_PURGE__ = 1;
      obs.disconnect();
      location.replace(location.origin + "/?purge=" + Date.now());
    }
  });
  obs.observe(root, { childList: true, subtree: true });
})();
