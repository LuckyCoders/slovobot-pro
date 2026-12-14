(function () {
  "use strict";

  var STORAGE_KEY = "slovobot-color-scheme";

  function redirectLegacyLangQuery() {
    var params = new URLSearchParams(window.location.search);
    var lang = (params.get("lang") || "").trim().toLowerCase();
    if (lang !== "en" && lang !== "ru") {
      return;
    }
    var docLang = (document.documentElement.lang || "en").toLowerCase();
    if (lang === docLang) {
      return;
    }
    var alt = document.querySelector('link[rel="alternate"][hreflang="' + lang + '"]');
    if (!alt) {
      return;
    }
    var targetHref = alt.getAttribute("href");
    if (!targetHref) {
      return;
    }
    try {
      var targetUrl = new URL(targetHref, window.location.href);
      if (targetUrl.origin !== window.location.origin) {
        return;
      }
      window.location.replace(targetUrl.pathname + (window.location.hash || ""));
    } catch (_err) {
      // Ignore malformed alternate URL.
    }
  }

  function systemIsDark() {
    return Boolean(window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches);
  }

  function readStoredScheme() {
    try {
      var val = window.localStorage.getItem(STORAGE_KEY);
      return val === "light" || val === "dark" ? val : null;
    } catch (_err) {
      return null;
    }
  }

  function writeStoredScheme(value) {
    try {
      if (value === "light" || value === "dark") {
        window.localStorage.setItem(STORAGE_KEY, value);
      } else {
        window.localStorage.removeItem(STORAGE_KEY);
      }
    } catch (_err) {
      // Storage blocked; apply theme in memory for the current session only.
    }
  }

  function applyScheme(stored) {
    var metaScheme = document.querySelector('meta[name="color-scheme"]');
    var metaTheme = document.getElementById("meta-theme-color");
    var schemeValue = stored || "light dark";
    var isDark = stored ? stored === "dark" : systemIsDark();

    if (metaScheme) {
      metaScheme.setAttribute("content", schemeValue);
    }
    document.documentElement.dataset.theme = isDark ? "dark" : "light";
    if (metaTheme) {
      metaTheme.setAttribute("content", isDark ? "#0b1120" : "#f8fafc");
    }

    var toggle = document.getElementById("theme-toggle");
    if (toggle) {
      var nextLabel = isDark
        ? toggle.getAttribute("data-label-light")
        : toggle.getAttribute("data-label-dark");
      if (nextLabel) {
        toggle.setAttribute("aria-label", nextLabel);
      }
    }
  }

  function initThemeToggle() {
    var toggle = document.getElementById("theme-toggle");
    applyScheme(readStoredScheme());

    if (toggle) {
      toggle.addEventListener("click", function () {
        var currentDark = document.documentElement.dataset.theme === "dark";
        var target = currentDark ? "light" : "dark";
        var sysDark = systemIsDark();
        var nextStored = (target === "dark") === sysDark ? null : target;
        writeStoredScheme(nextStored);
        applyScheme(nextStored);
      });
    }

    window.addEventListener("storage", function (ev) {
      if (ev.key === STORAGE_KEY) {
        applyScheme(readStoredScheme());
      }
    });

    if (window.matchMedia) {
      var mq = window.matchMedia("(prefers-color-scheme: dark)");
      var onMediaChange = function () {
        if (!readStoredScheme()) {
          applyScheme(null);
        }
      };
      if (typeof mq.addEventListener === "function") {
        mq.addEventListener("change", onMediaChange);
      }
    }
  }

  function initCopyButtons() {
    var liveRegion = document.getElementById("copy-status");
    var buttons = document.querySelectorAll("[data-copy-target], [data-copy-text]");
    var announceToggle = false;

    function announce(message) {
      if (!liveRegion) {
        return;
      }
      announceToggle = !announceToggle;
      liveRegion.textContent = announceToggle ? message + "\u00a0" : message;
    }

    buttons.forEach(function (btn) {
      var resetTimer = null;

      function setTemporaryLabel(label, defaultLabel) {
        btn.textContent = label;
        announce(label);
        if (resetTimer !== null) {
          window.clearTimeout(resetTimer);
        }
        resetTimer = window.setTimeout(function () {
          btn.textContent = defaultLabel;
          if (liveRegion) {
            liveRegion.textContent = "";
          }
          resetTimer = null;
        }, 2000);
      }

      btn.addEventListener("click", function () {
        var text = btn.getAttribute("data-copy-text");
        if (!text) {
          var targetId = btn.getAttribute("data-copy-target");
          var el = targetId ? document.getElementById(targetId) : null;
          text = el ? el.textContent : "";
        }
        var defaultLabel = btn.getAttribute("data-label-default") || btn.textContent;
        var copiedLabel = btn.getAttribute("data-label-copied") || "Copied";
        var errorLabel = btn.getAttribute("data-label-error") || "Copy failed";

        if (!text || !navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
          setTemporaryLabel(errorLabel, defaultLabel);
          return;
        }

        navigator.clipboard.writeText(text.trim()).then(function () {
          setTemporaryLabel(copiedLabel, defaultLabel);
        }).catch(function () {
          setTemporaryLabel(errorLabel, defaultLabel);
        });
      });
    });
  }

  function initStickerLightbox() {
    var dialog = document.getElementById("sticker-lightbox");
    var stage = document.getElementById("lightbox-stage");
    var caption = document.getElementById("lightbox-caption");
    var closeBtn = document.getElementById("lightbox-close");
    if (!dialog || !stage || !caption || typeof dialog.showModal !== "function") {
      return;
    }

    function clearStage() {
      while (stage.firstChild) {
        stage.removeChild(stage.firstChild);
      }
    }

    var ALLOWED_STICKER_RE = /^(?:\.\.\/)?assets\/img\/[a-z0-9-]+\.webp$/;

    var triggers = document.querySelectorAll("[data-lightbox-src]");
    triggers.forEach(function (btn) {
      btn.addEventListener("click", function () {
        var rawSrc = (btn.getAttribute("data-lightbox-src") || "").trim();
        var alt = btn.getAttribute("data-lightbox-alt") || "";
        var label = btn.getAttribute("data-lightbox-caption") || alt;
        if (!ALLOWED_STICKER_RE.test(rawSrc)) {
          return;
        }
        var safeUrl;
        try {
          safeUrl = new URL(rawSrc, window.location.href);
        } catch (_err) {
          return;
        }
        if (safeUrl.origin !== window.location.origin) {
          return;
        }
        clearStage();
        var img = document.createElement("img");
        img.src = safeUrl.pathname;
        img.alt = alt;
        img.width = parseInt(btn.getAttribute("data-lightbox-width") || "512", 10) || 512;
        img.height = parseInt(btn.getAttribute("data-lightbox-height") || "512", 10) || 512;
        stage.appendChild(img);
        caption.textContent = label;
        dialog.showModal();
      });
    });

    if (closeBtn) {
      closeBtn.addEventListener("click", function () {
        dialog.close();
      });
    }

    if (!("closedBy" in HTMLDialogElement.prototype)) {
      var pointerDownOutside = false;

      function isOutside(ev) {
        var rect = dialog.getBoundingClientRect();
        return (
          ev.clientX < rect.left ||
          ev.clientX > rect.right ||
          ev.clientY < rect.top ||
          ev.clientY > rect.bottom
        );
      }

      dialog.addEventListener("pointerdown", function (ev) {
        pointerDownOutside = isOutside(ev);
      });

      dialog.addEventListener("pointerup", function (ev) {
        if (pointerDownOutside && isOutside(ev)) {
          dialog.close();
        }
        pointerDownOutside = false;
      });
    }

    dialog.addEventListener("close", function () {
      clearStage();
    });
  }

  redirectLegacyLangQuery();
  initThemeToggle();
  initCopyButtons();
  initStickerLightbox();
})();
