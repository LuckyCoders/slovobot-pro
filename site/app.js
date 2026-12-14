(function () {
  "use strict";

  var STORAGE_KEY = "slovobot-color-scheme";

  function redirectLegacyLangQuery() {
    var params = new URLSearchParams(window.location.search);
    var lang = params.get("lang");
    if (!lang) {
      return;
    }
    var docLang = (document.documentElement.lang || "en").toLowerCase();
    var hash = window.location.hash || "";
    if (lang === "ru" && docLang !== "ru") {
      window.location.replace("ru/" + hash);
    } else if (lang === "en" && docLang !== "en") {
      window.location.replace("../" + hash);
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
    document.documentElement.style.colorScheme = schemeValue;
    if (metaTheme) {
      metaTheme.setAttribute("content", isDark ? "#0b1120" : "#f8fafc");
    }

    var toggle = document.getElementById("theme-toggle");
    if (toggle) {
      toggle.setAttribute("aria-pressed", isDark ? "true" : "false");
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

  function initTabs() {
    var tablists = document.querySelectorAll('[role="tablist"]');
    tablists.forEach(function (tablist) {
      var tabs = Array.prototype.slice.call(tablist.querySelectorAll('[role="tab"]'));
      if (!tabs.length) {
        return;
      }

      function activate(tab, moveFocus) {
        tabs.forEach(function (item) {
          var selected = item === tab;
          item.setAttribute("aria-selected", selected ? "true" : "false");
          item.setAttribute("tabindex", selected ? "0" : "-1");
          var panelId = item.getAttribute("aria-controls");
          var panel = panelId ? document.getElementById(panelId) : null;
          if (panel) {
            panel.hidden = !selected;
          }
        });
        if (moveFocus) {
          tab.focus();
        }
      }

      // Initialize progressive enhancement: collapse non-active panels only once JS runs.
      var initial = tabs.find(function (t) {
        return t.getAttribute("aria-selected") === "true";
      }) || tabs[0];
      activate(initial, false);

      tabs.forEach(function (tab, index) {
        tab.addEventListener("click", function () {
          activate(tab, false);
        });
        tab.addEventListener("keydown", function (ev) {
          var nextIdx = null;
          if (ev.key === "ArrowRight") {
            nextIdx = (index + 1) % tabs.length;
          } else if (ev.key === "ArrowLeft") {
            nextIdx = (index - 1 + tabs.length) % tabs.length;
          } else if (ev.key === "Home") {
            nextIdx = 0;
          } else if (ev.key === "End") {
            nextIdx = tabs.length - 1;
          }
          if (nextIdx !== null) {
            ev.preventDefault();
            activate(tabs[nextIdx], true);
          }
        });
      });
    });
  }

  function initCopyButtons() {
    var liveRegion = document.getElementById("copy-status");
    var buttons = document.querySelectorAll("[data-copy-target], [data-copy-text]");
    buttons.forEach(function (btn) {
      btn.addEventListener("click", function () {
        var text = btn.getAttribute("data-copy-text");
        if (!text) {
          var targetId = btn.getAttribute("data-copy-target");
          var el = targetId ? document.getElementById(targetId) : null;
          text = el ? el.textContent : "";
        }
        if (!text || !navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
          return;
        }
        var defaultLabel = btn.getAttribute("data-label-default") || btn.textContent;
        var copiedLabel = btn.getAttribute("data-label-copied") || "Copied";
        navigator.clipboard.writeText(text.trim()).then(function () {
          btn.textContent = copiedLabel;
          if (liveRegion) {
            liveRegion.textContent = copiedLabel;
          }
          window.setTimeout(function () {
            btn.textContent = defaultLabel;
          }, 1800);
        }).catch(function () {
          // Clipboard permission denied; leave label unchanged.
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

    var triggers = document.querySelectorAll("[data-lightbox-src]");
    triggers.forEach(function (btn) {
      btn.addEventListener("click", function () {
        var src = btn.getAttribute("data-lightbox-src");
        var alt = btn.getAttribute("data-lightbox-alt") || "";
        var label = btn.getAttribute("data-lightbox-caption") || alt;
        if (!src) {
          return;
        }
        clearStage();
        var img = document.createElement("img");
        img.src = src;
        img.alt = alt;
        img.width = 512;
        img.height = 512;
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
    dialog.addEventListener("click", function (ev) {
      if (ev.target === dialog) {
        dialog.close();
      }
    });
    dialog.addEventListener("close", function () {
      clearStage();
    });
  }

  redirectLegacyLangQuery();
  initThemeToggle();
  initTabs();
  initCopyButtons();
  initStickerLightbox();
})();
