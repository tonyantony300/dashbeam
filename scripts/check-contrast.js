// WCAG contrast for every text/background token pair in index.css, light and dark.
// Usage: node scripts/check-contrast.js   (exit 1 when a required pair fails)
// Only the :root (light) and .dark blocks are read; named [data-theme] palettes are not checked.
// shortcut: handles only var(), oklch(), --alpha(c / n%) and color-mix(in srgb, ...), the forms index.css uses.
import { readFileSync } from 'node:fs'

const css = readFileSync('frontend/src/index.css', 'utf8')

function vars(selector) {
	const out = {}
	const re = new RegExp(`(?:^|\\n)${selector.replace('.', '\\.')}\\s*\\{([\\s\\S]*?)\\n\\}`, 'g')
	for (const [, body] of css.matchAll(re))
		for (const [, name, value] of body.matchAll(/(--[\w-]+):\s*([^;]+);/g))
			out[name] = value.trim().replace(/\s+/g, ' ')
	return out
}
const light = vars(':root')
const dark = { ...light, ...vars('.dark') }

// Split "a, b" at top-level commas.
const split = (s, sep) => {
	const parts = []
	let depth = 0
	let cur = ''
	for (const ch of s) {
		if (ch === '(') depth++
		if (ch === ')') depth--
		if (ch === sep && depth === 0) {
			parts.push(cur.trim())
			cur = ''
		} else cur += ch
	}
	parts.push(cur.trim())
	return parts
}

// Colours are linear-free sRGB [r, g, b, a], channels 0..1.
function oklchToSrgb(L, C, hDeg) {
	const h = (hDeg * Math.PI) / 180
	const a = C * Math.cos(h)
	const b = C * Math.sin(h)
	const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
	const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
	const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
	const lin = [
		4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
		-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
		-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
	]
	return lin.map((v) => {
		const c = Math.min(1, Math.max(0, v))
		return c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055
	})
}

function resolve(value, scope, depth = 0) {
	if (depth > 20) throw new Error(`token cycle at ${value}`)
	const v = value.trim()
	let m = v.match(/^var\((--[\w-]+)\)$/)
	if (m) {
		if (!(m[1] in scope)) throw new Error(`undefined ${m[1]}`)
		return resolve(scope[m[1]], scope, depth + 1)
	}
	m = v.match(/^oklch\(([\d.]+%?) ([\d.]+) ([\d.]+)(?: \/ ([\d.]+)%)?\)$/)
	if (m) {
		const L = m[1].endsWith('%') ? Number.parseFloat(m[1]) / 100 : Number(m[1])
		return [...oklchToSrgb(L, Number(m[2]), Number(m[3])), m[4] ? Number(m[4]) / 100 : 1]
	}
	m = v.match(/^--alpha\((.+) \/ ([\d.]+)%\)$/)
	if (m) {
		const [r, g, b] = resolve(m[1], scope, depth + 1)
		return [r, g, b, Number(m[2]) / 100]
	}
	m = v.match(/^color-mix\(in srgb, (.+)\)$/)
	if (m) {
		const [a, b] = split(m[1], ',').map((p) => {
			const pm = p.match(/^(.*?)(?: ([\d.]+)%)?$/)
			return { c: resolve(pm[1], scope, depth + 1), p: pm[2] ? Number(pm[2]) / 100 : null }
		})
		const pa = a.p ?? 1 - (b.p ?? 0.5)
		return [0, 1, 2].map((i) => a.c[i] * pa + b.c[i] * (1 - pa)).concat(1)
	}
	throw new Error(`cannot parse "${v}"`)
}

const over = (top, bottom) => {
	const a = top[3]
	return [0, 1, 2].map((i) => top[i] * a + bottom[i] * (1 - a)).concat(1)
}
const lum = ([r, g, b]) => {
	const f = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
	return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}
const ratio = (fg, bg) => {
	const [hi, lo] = [lum(fg), lum(bg)].sort((x, y) => y - x)
	return (hi + 0.05) / (lo + 0.05)
}

// [foreground, background, minimum ratio, note]
const TEXT = 4.5
const UI = 3
const pairs = [
	['foreground', 'background', TEXT],
	['card-foreground', 'card', TEXT],
	['popover-foreground', 'popover', TEXT],
	['primary-foreground', 'primary', TEXT],
	['secondary-foreground', 'secondary', TEXT],
	['accent-foreground', 'accent', TEXT],
	['muted-foreground', 'background', TEXT],
	['muted-foreground', 'card', TEXT],
	['muted-foreground', 'muted', TEXT],
	['destructive-foreground', 'destructive', TEXT],
	['success-foreground', 'success', TEXT],
	['warning-foreground', 'warning', TEXT],
	['info-foreground', 'info', TEXT],
	['destructive', 'background', TEXT],
	['success', 'background', TEXT],
	['warning', 'background', TEXT],
	['info', 'background', TEXT],
	['presence', 'background', UI],
	['ring', 'background', UI],
	['sidebar-foreground', 'sidebar', TEXT],
	['sidebar-primary-foreground', 'sidebar-primary', TEXT],
	['sidebar-accent-foreground', 'sidebar-accent', TEXT],
	// Informational: field and divider edges are deliberately faint in this design.
	['input', 'background', UI, 'info'],
	['border', 'background', UI, 'info'],
]

let failed = 0
for (const [name, scope] of [['light', light], ['dark', dark]]) {
	const bg = resolve(scope['--background'], scope)
	const get = (token) => {
		const c = resolve(scope[`--${token}`], scope)
		return c[3] < 1 ? over(c, bg) : c
	}
	console.log(`\n${name}`)
	for (const [fg, back, min, note] of pairs) {
		// Translucent surfaces (muted, accent) are composited over the page background first.
		const backColor = get(back)
		const fgColor = get(fg)
		const r = ratio(over([...fgColor.slice(0, 3), 1], backColor), backColor)
		const ok = r >= min
		if (!ok && !note) failed++
		console.log(
			`${ok ? 'PASS' : note ? 'INFO' : 'FAIL'}  ${r.toFixed(2).padStart(5)}:1  (>= ${min})  ${fg} on ${back}`
		)
	}
}
if (failed) {
	console.error(`\n${failed} required pair(s) below WCAG AA.`)
	process.exit(1)
}
console.log('\nAll required pairs meet WCAG AA.')
