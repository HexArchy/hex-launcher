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
  "no-dupe-keys": "error",
  "no-redeclare": "error",
  "no-shadow-restricted-names": "error",
  "prefer-const": "off",
};

export default [
  { ignores: ["crates/hex-app/ui/**/mock-real.json", "crates/hex-app/ui/**/mock-local.js", "node_modules/**", "target/**", "tests/**"] },
  js.configs.recommended,
  {
    // ES modules of the interface
    files: ["crates/hex-app/ui/**/*.js"],
    languageOptions: {
      ecmaVersion: 2024,
      sourceType: "module",
      globals: { ...globals.browser, __TAURI__: "readonly" },
    },
    rules: common,
  },
  {
    // classic scripts loaded before the app (guard.js) and the sandboxed addon frame
    files: ["crates/hex-app/ui/js/guard.js", "crates/hex-app/ui/addon-runtime/frame.js"],
    languageOptions: { sourceType: "script", globals: { ...globals.browser } },
    rules: common,
  },
  {
    // addon examples run in a Worker sandbox and only see the `hex` object
    files: ["examples/addons/**/*.js"],
    languageOptions: { sourceType: "script", globals: { ...globals.worker, hex: "readonly" } },
    rules: common,
  },
  {
    files: ["eslint.config.js"],
    languageOptions: { sourceType: "module", globals: { ...globals.node } },
  },
];
