// ESLint flat config, used only by CI (.github/workflows/ci.yml, job "eslint"). The app itself has no node and no bundler.
import js from "@eslint/js";
import globals from "globals";

const common = {
  eqeqeq: ["error", "always", { null: "ignore" }],
  "no-unused-vars": ["error", { args: "none", caughtErrors: "none", varsIgnorePattern: "^_" }],
  "no-undef": "error",
  "no-var": "off",
  "no-implicit-globals": "off",
  "no-eval": "error",
  "no-implied-eval": "error",
  "no-new-func": "error",
  "no-script-url": "error",
  "no-throw-literal": "error",
  // control characters are matched on purpose where untrusted text is sanitised
  "no-control-regex": "off",
  "no-dupe-keys": "error",
  "no-redeclare": "error",
  "no-shadow-restricted-names": "error",
  "prefer-const": "off",
};

export default [
  { ignores: ["crates/hex-app/ui/**/mock-real.json", "crates/hex-app/ui/**/mock-local.js", "crates/*/tests/fixtures/**", "crates/hex-phone/web/vendor/**", "node_modules/**", "target/**", "tests/**", "site/dist/**", "site/.cache/**",
    "tools/mac/probe.js"] },   // probe.js: the body of an async function, `await` and `return` at the top level
  js.configs.recommended,
  {
    // ES modules of the interface
    files: ["crates/hex-app/ui/**/*.js", "crates/hex-phone/web/*.js"],
    languageOptions: {
      ecmaVersion: 2024,
      sourceType: "module",
      globals: { ...globals.browser, __TAURI__: "readonly" },
    },
    rules: common,
  },
  {
    // classic scripts loaded before the app (guard.js) and the sandboxed addon frame
    files: ["crates/hex-app/ui/js/guard.js", "crates/hex-app/ui/js/head.js", "crates/hex-app/ui/addon-runtime/frame.js"],
    languageOptions: { sourceType: "script", globals: { ...globals.browser } },
    rules: common,
  },
  {
    // addon examples run in a Worker sandbox and only see the `hex` object
    // (from API 2 on they may use `await` at the top level, which ESLint knows only in modules)
    files: ["examples/addons/**/*.js", "sdk/templates/**/*.js"],
    languageOptions: { ecmaVersion: 2024, sourceType: "module", globals: { ...globals.worker, hex: "readonly" } },
    rules: common,
  },
  {
    // Tauri's invoke() rejects with plain strings/objects, and the mocks and the addon bridge mirror that on purpose
    files: ["crates/hex-app/ui/mock*.js", "crates/hex-app/ui/js/addons.js"],
    rules: { "no-throw-literal": "off" },
  },
  {
    // scripts injected over CDP by the e2e and perf harnesses (run as page scripts in the app window)
    files: ["crates/hex-e2e/js/**/*.js", "crates/hex-perf/js/**/*.js"],
    languageOptions: { ecmaVersion: 2024, sourceType: "script", globals: { ...globals.browser } },
    rules: { ...common, "no-unused-vars": ["error", { args: "none", caughtErrors: "none", varsIgnorePattern: "^_", argsIgnorePattern: "^_" }] },
  },
  {
    // put into the pages of the browser beside a game, with HEX in front of it (src/overlay/web.rs)
    files: ["crates/hex-app/src/overlay/web.js"],
    languageOptions: { ecmaVersion: 2024, sourceType: "script", globals: { ...globals.browser, HEX: "readonly" } },
    rules: { ...common },
  },
  {
    // the public site: the demo backend staged over the interface (modules), its boot script, the page's own script,
    // and the Freedoom page shell (tools/build-site.ps1)
    files: ["site/demo/**/*.js", "site/phone/*.js"],
    languageOptions: { ecmaVersion: 2024, sourceType: "module", globals: { ...globals.browser } },
    rules: { ...common, "no-throw-literal": "off" },
  },
  {
    files: ["site/demo/demo/boot.js", "site/src/assets/site.js", "site/games/**/*.js"],
    languageOptions: { ecmaVersion: 2024, sourceType: "script", globals: { ...globals.browser } },
    rules: common,
  },
  {
    // site build helpers (node): the headless-browser driver, the game art, the media
    files: ["tools/site/**/*.mjs", "tools/installer-art.mjs", "tools/release-notes.mjs", "tools/legible.mjs", "tools/align.mjs", "tools/walk.mjs", "tools/monkey.mjs", "tools/sections.mjs", "tools/a11y.mjs", "tools/touch.mjs", "tools/steam-art.mjs", "tools/perf-ui.mjs", "tools/perf-play.mjs", "tools/start-files.mjs", "tools/search-words.mjs", "tools/sounds.mjs", "tools/mac/*.mjs", "tools/phone-page.mjs", "tools/i18n.mjs", "tools/fold-i18n.mjs", "tools/data.mjs", "tools/contract.mjs", "tools/contract/*.mjs", "crates/hex-addon-cli/src/*.mjs"],
    languageOptions: { ecmaVersion: 2024, sourceType: "module", globals: { ...globals.node } },
    rules: common,
  },
  {
    files: ["eslint.config.js"],
    languageOptions: { sourceType: "module", globals: { ...globals.node } },
  },
];
