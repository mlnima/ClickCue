import js from "@eslint/js";
import globals from "globals";

export default [
  { ignores: ["target/**", "node_modules/**", "gen/**"] },
  js.configs.recommended,
  {
    files: ["ui/**/*.js", "src/*.js", "browser-group/*.js"],
    languageOptions: { globals: globals.browser },
  },
  { files: ["scripts/*.js", "eslint.config.js"], languageOptions: { globals: globals.node } },
];
