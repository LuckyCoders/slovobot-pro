(function () {
  var STORAGE_KEY = "slovobot-color-scheme";
  var metaScheme = document.querySelector('meta[name="color-scheme"]');
  var metaTheme = document.getElementById("meta-theme-color");
  var stored = null;

  try {
    var raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw === "light" || raw === "dark") {
      stored = raw;
    }
  } catch (_err) {
    stored = null;
  }

  var schemeValue = stored || "light dark";
  if (metaScheme) {
    metaScheme.setAttribute("content", schemeValue);
  }

  var isDark = stored
    ? stored === "dark"
    : Boolean(window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches);

  document.documentElement.dataset.theme = isDark ? "dark" : "light";
  document.documentElement.style.colorScheme = schemeValue;
  if (metaTheme) {
    metaTheme.setAttribute("content", isDark ? "#0b1120" : "#f8fafc");
  }
})();
