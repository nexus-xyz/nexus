import js from '@eslint/js'
import boundaries from 'eslint-plugin-boundaries'
import hooks from 'eslint-plugin-react-hooks'
import globals from 'globals'
import ts from 'typescript-eslint'

// The layers of the renderer (docs/ARCHITECTURE.md). A layer uses the ones under it, never the ones over it.
const R = 'src/renderer/src'
const LAYERS = {
  app: ['feature', 'models', 'services', 'ui', 'lib'],
  feature: ['feature', 'models', 'services', 'ui', 'lib'],
  models: ['services', 'lib'],
  services: ['lib'],
  ui: ['lib'],
  lib: [],
}
const to = (types) => ({ to: { element: { types: [...types, 'shared'] } } })

const IMPORTS = [
  { group: ['@/features/*/*'], message: "Use another feature through its index.ts: '@/features/<name>'." },
  { group: ['electron', 'electron/*', 'node:*'], message: 'The page runs in a browser too. Use services/platform.' },
]

// How things look and move is in ui/ and tokens.css, by name (docs/CONTRIBUTING.md, "How things look and move"). In a class
// name or a style of a feature these are errors.
const LOOK = [
  [String.raw`(^|[\s:])(-?(duration|delay)-|ease-|transition($|\s|-(?!state\b))|\[(transition|animation))`, 'A duration or a curve of its own. Use a part of ui/ that moves, or transition-state, slide-mark or slide-panel.'],
  [String.raw`(^|[\s:])animate-(?!(arrive|breathe|facet|fade|fade-late|wait|pop|quick|sent|spin)\b)`, 'An animation of its own. There are animate-arrive, -breathe, -facet, -fade, -fade-late, -wait, -pop, -quick, -sent and -spin, and the parts of ui/ that move by themselves.'],
  [String.raw`(^|[\s:])(drop-|inset-|text-)?shadow($|\s|-(?!(sm|field|asks|waits|panel|pop|composer|raised|solid|sunk|knob|key|none)\b))`, 'A shadow of its own. There are shadow-sm, -field, -asks, -waits, -panel, -pop, -composer, and for controls -raised, -solid, -sunk, -knob, -key.'],
  [String.raw`(^|\s)((group|peer)-)?(active|hover|open|data-\[[^\]]*\]):-?scale-`, 'Words and icons are never scaled: they are drawn again at each size, and that flickers. Say it with a fill (`press`).'],
  [String.raw`(^|[\s:])rounded(-(t|r|b|l|s|e|tl|tr|bl|br|ss|se|es|ee))?($|\s|-(?!(xs|sm|control|md|lg|shell|tool|full|none|t|r|b|l|s|e|tl|tr|bl|br|ss|se|es|ee)\b))`, 'A corner outside the scale. There are rounded-xs (4), -sm (6), -control (8), -md (12), -lg (16) and -full, and for a message box -shell (18) and -tool (10).'],
  [String.raw`(^|[^&\w])#((?=\d*[a-fA-F])[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})\b(?![\w-])|\b(rgba?|hsla?|oklch|oklab|light-dark)\(|(^|[\s:])(bg|text|border|ring|fill|stroke)-(black|white)\b`, 'A colour of its own. Use one of tokens.css, such as bg-card or var(--color-info).'],
]
const words = (test) => `:matches(JSXAttribute[name.name=/^(className|style)$/], CallExpression[callee.name='cn'], VariableDeclarator, Property) :matches(Literal[value=/${test}/], TemplateElement[value.raw=/${test}/])`

export default ts.config(
  { ignores: ['electron.vite.config.ts.*.mjs', 'out', 'dist', 'node_modules', 'resources', 'src/shared/nexus-kit', 'src/shared/view-models/fixtures'] },
  js.configs.recommended,
  ...ts.configs.recommended,
  { languageOptions: { globals: { ...globals.node } }, rules: { 'no-empty': ['error', { allowEmptyCatch: true }], '@typescript-eslint/no-unused-expressions': ['error', { allowShortCircuit: true, allowTernary: true }], '@typescript-eslint/consistent-type-imports': ['error', { fixStyle: 'inline-type-imports' }], '@typescript-eslint/no-unused-vars': ['error', { ignoreRestSiblings: true, argsIgnorePattern: '^_' }], 'no-console': 'off' } },
  { files: ['**/*.cjs'], rules: { '@typescript-eslint/no-require-imports': 'off' } },
  {
    files: [`${R}/**/*.{ts,tsx}`],
    plugins: { boundaries, 'react-hooks': hooks },
    languageOptions: { globals: globals.browser },
    settings: {
      'import/resolver': { typescript: { project: 'tsconfig.web.json' } },
      'boundaries/elements': [
        { type: 'app', pattern: `${R}/app` },
        { type: 'feature', pattern: `${R}/features/*`, capture: ['name'] },
        { type: 'models', pattern: `${R}/models` },
        { type: 'services', pattern: `${R}/services` },
        { type: 'ui', pattern: `${R}/ui` },
        { type: 'lib', pattern: `${R}/lib` },
        { type: 'shared', pattern: 'src/shared' },
      ],
    },
    rules: {
      ...hooks.configs.recommended.rules,
      'boundaries/dependencies': [
        'error',
        { default: 'disallow', message: 'A layer uses only the layers under it: app > features > models > services > lib, and ui > lib (docs/ARCHITECTURE.md).', policies: Object.entries(LAYERS).map(([type, types]) => ({ from: { element: { type } }, allow: to(types) })) },
      ],
      'no-restricted-imports': ['error', { patterns: IMPORTS }],
    },
  },
  {
    // Only the platform may know what is outside the page.
    files: [`${R}/{app,features,models,ui,lib}/**/*.{ts,tsx}`],
    rules: { 'no-restricted-globals': ['error', ...['fetch', 'WebSocket', 'localStorage', 'sessionStorage'].map((name) => ({ name, message: 'Use services/.' }))], 'no-restricted-properties': ['error', { object: 'window', property: 'nexus', message: 'Use services/platform.' }] },
  },
  {
    files: [`${R}/{app,features}/**/*.{ts,tsx}`],
    ignores: ['**/*.test.{ts,tsx}'],
    rules: {
      'no-restricted-syntax': [
        'error',
        ...LOOK.map(([test, message]) => ({ selector: words(test), message })),
        { selector: 'Property[key.name=/^(boxShadow|borderRadius|transition|animation)/]', message: 'A look or a motion of its own. It belongs in a part of ui/ or in tokens.css.' },
        { selector: "JSXElement[openingElement.name.name=/^(PopoverContent|MenuContent|MenuSub|ContextMenu|HoverCard|SearchMenu|Dialog|Sheet)$/] JSXOpeningElement[name.name='Suspense']:not([attributes.length>0])", message: 'The box would open empty and then grow. It waits for its content by itself (ui/Comes.tsx): leave this out.' },
        { selector: "CallExpression[callee.property.name='animate']", message: 'A motion of its own. Use AnimatedList, Swap, Collapse, Highlight or slideFrom of ui/.' },
      ],
    },
  },
  {
    // A store of one person must not show in another's window.
    files: [`${R}/{features,models}/**/*.{ts,tsx}`],
    ignores: [`${R}/models/{scope,kept}.ts`],
    rules: {
      'no-restricted-imports': [
        'error',
        { paths: [{ name: 'zustand', importNames: ['create'], message: 'Use scopedStore (starts over with the person), deviceStore (true whoever is signed in) or kept (stays on this device).' }], patterns: IMPORTS },
      ],
    },
  },
)
