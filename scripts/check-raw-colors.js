// Fails on raw colours in feature code. Every colour lives in frontend/src/index.css.
// Usage: node scripts/check-raw-colors.js [paths...]   (default: frontend/src)
// A single line can opt out with a `design-system-allow: <reason>` comment.
// shortcut: line-based regexes, not a CSS/JSX parser; port to Stylelint if autofix is wanted.
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, relative, sep } from 'node:path'

const TOKEN_FILE = 'frontend/src/index.css'
// Generated or non-UI code: never scanned.
const SKIP = [/\/wasm\//, /\/locales\//, /\.test\.tsx?$/, /\.d\.ts$/]

// Justified exceptions. `rules` names what is allowed; every entry needs a reason.
const ALLOW = [
	{
		path: 'frontend/src/components/ui/',
		rules: ['dark', 'edge'],
		reason:
			'vendored coss ui: dark: variants and white/black alpha highlight edges (--theme(--color-white/6%)) are part of its depth styling',
	},
	{
		path: 'frontend/src/components/sections/ShareLink.tsx',
		rules: ['palette'],
		reason: 'a QR code needs a white quiet zone in every theme to stay scannable',
	},
]

const PALETTE =
	'white|black|slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose'
const UTILITY =
	'bg|text|border|ring|fill|stroke|from|via|to|outline|decoration|shadow|accent|caret|divide|placeholder'

const RULES = [
	{
		id: 'palette',
		re: new RegExp(
			`(?<![\\w-])(?:[\\w-]+:)*(?:${UTILITY})-(?:${PALETTE})(?:-\\d{2,3})?(?:\\/\\d+)?(?![\\w-])`
		),
		msg: (m) =>
			`Tailwind palette class "${m}". Use a semantic token utility: bg-background, bg-card, bg-muted, text-foreground, text-muted-foreground, border-border, bg-primary text-primary-foreground, bg-destructive, bg-success, bg-warning, bg-info, bg-presence, bg-scrim.`,
	},
	{
		id: 'arbitrary',
		re: /-\[(?:#|rgba?\(|hsla?\(|oklch\(|oklab\()[^\]]*\]/,
		msg: (m) =>
			`Arbitrary colour value "${m}". Add or reuse a token in frontend/src/index.css, then use its utility.`,
	},
	{
		id: 'hex',
		re: /(?<![a-zA-Z0-9&/-])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?![\w-])/,
		msg: (m) =>
			`Hex colour ${m} outside the token file. Reference a semantic token: var(--background), var(--primary), ...`,
	},
	{
		id: 'function',
		re: /(?<![a-zA-Z0-9-])(?:rgba?|hsla?|oklch|oklab|lab|lch|hwb)\(/,
		msg: (m) =>
			`Raw colour function ${m}...) outside the token file. Define it as a primitive in frontend/src/index.css and use the semantic token that references it.`,
	},
	{
		id: 'edge',
		re: /--color-(?:white|black|[a-z]+-\d{2,3})\b/,
		msg: (m) =>
			`Palette variable ${m}. Use a semantic token (var(--border), var(--scrim), ...) or add one in frontend/src/index.css.`,
	},
	{
		id: 'primitive',
		re: /var\(--(?:neutral|red|emerald|amber|blue)-\d+\)/,
		msg: (m) =>
			`Primitive token ${m} in feature code. Primitives are for index.css only; use a semantic token.`,
	},
	{
		id: 'dark',
		re: /(?:^|[\s"'`{])dark:[\w[-]/,
		msg: () =>
			'dark: variant in feature code. Dark mode comes from token values; use semantic utilities so the .dark token set applies automatically.',
	},
	{
		id: 'dark-selector',
		re: /(?:^|[\s,}])\.dark[\s.:{[>~+,)]/,
		msg: () =>
			'.dark selector outside the token file. Move the value into a semantic token defined under :root and .dark.',
	},
]

function* walk(target) {
	if (statSync(target).isFile()) return yield target
	for (const entry of readdirSync(target, { withFileTypes: true })) {
		if (entry.name === 'node_modules') continue
		yield* walk(join(target, entry.name))
	}
}

const posix = (p) => relative('.', p).split(sep).join('/')
const roots = process.argv.slice(2)
const findings = []

for (const root of roots.length ? roots : ['frontend/src']) {
	for (const file of walk(root)) {
		const path = posix(file)
		if (!/\.(css|tsx?|jsx?|html)$/.test(path)) continue
		if (path === TOKEN_FILE || SKIP.some((re) => re.test(`/${path}`))) continue
		const allowed = new Set(
			ALLOW.filter((a) => path.startsWith(a.path)).flatMap((a) => a.rules)
		)
		readFileSync(file, 'utf8')
			.split(/\r?\n/)
			.forEach((line, i) => {
				if (line.includes('design-system-allow')) return
				for (const rule of RULES) {
					if (allowed.has(rule.id)) continue
					const match = line.match(rule.re)
					if (match) findings.push(`${path}:${i + 1}: ${rule.msg(match[0].trim())}`)
				}
			})
	}
}

for (const f of findings) console.error(f)
if (findings.length) {
	console.error(
		`\n${findings.length} raw colour finding(s). Fix them, or add a justified entry to ALLOW in scripts/check-raw-colors.js, or a "design-system-allow: <reason>" comment on the line.`
	)
	process.exit(1)
}
console.log('No raw colours outside frontend/src/index.css.')
