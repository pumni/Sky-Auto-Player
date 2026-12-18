import babelParser from '@babel/eslint-parser';
import reactHooks from 'eslint-plugin-react-hooks';
import globals from 'globals';

const typescriptParserOptions = {
  requireConfigFile: false,
  babelOptions: {
    presets: [
      ['@babel/preset-typescript', { ignoreExtensions: true }],
      ['@babel/preset-react', { runtime: 'automatic' }],
    ],
  },
};

const remainingCoreRules = {
  'no-empty': 'error',
  'no-empty-static-block': 'error',
  'no-invalid-regexp': 'error',
  'no-unexpected-multiline': 'error',
  'no-unused-labels': 'error',
  'no-useless-assignment': 'error',
};

export default [
  {
    ignores: [
      'dist/**',
      'coverage/**',
      'src-tauri/**',
      'src/bridge/generated/**',
      'playwright-report/**',
      'test-results/**',
    ],
  },
  {
    files: ['**/*.{js,mjs,cjs}'],
    languageOptions: {
      globals: globals.node,
    },
    rules: {
      ...remainingCoreRules,
      'no-delete-var': 'error',
      'no-octal': 'error',
      'no-undef': 'error',
      'no-unused-vars': 'error',
    },
  },
  {
    files: ['**/*.{ts,tsx}'],
    languageOptions: {
      parser: babelParser,
      parserOptions: typescriptParserOptions,
    },
    rules: remainingCoreRules,
  },
  {
    files: ['src/**/*.{ts,tsx}'],
    languageOptions: {
      globals: globals.browser,
    },
    ...reactHooks.configs.flat.recommended,
  },
];
