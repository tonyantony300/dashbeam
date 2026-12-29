import { matchLocale } from '../lib/locale-match'
import en from '../locales/en/common.json'

type Translations = Record<string, unknown>

export interface TranslationResources {
	[language: string]: {
		[namespace: string]: Translations
	}
}

export interface I18nInstance {
	language: string
	fallbackLng: string
	resources: TranslationResources
	namespaces: string[]
	defaultNS: string
	changeLanguage: (lng: string) => void
	t: (key: string, options?: Record<string, unknown>) => string
}

// Every language is its own chunk except English, the fallback, which has to
// be there whatever else fails to load.
const localeLoaders = import.meta.glob<Translations>(
	['../locales/*/common.json', '!../locales/en/common.json'],
	{ import: 'default' }
)

const availableLanguages = [
	'en',
	...Object.keys(localeLoaders).map((path) => path.split('/')[2]),
]

const resources: TranslationResources = { en: { common: en } }

/** Must finish before `language` is switched to, or its keys show in English. */
export const loadTranslations = async (language: string): Promise<void> => {
	if (resources[language]) return
	const load = localeLoaders[`../locales/${language}/common.json`]
	resources[language] = { common: await load() }
}

// A choice that couldn't be saved. It still applies, until the app closes.
let unsavedLanguage: string | null = null

// The user's choice first, then the OS/browser language, then English.
export const resolveLanguage = (): string => {
	if (unsavedLanguage) return unsavedLanguage

	let stored: string | null = null
	try {
		stored = localStorage.getItem('altsendme-language')
	} catch {
		// Continue with browser-locale detection when storage is unavailable.
	}
	if (stored && availableLanguages.includes(stored)) return stored

	try {
		return matchLocale(navigator.language, availableLanguages) || 'en'
	} catch {
		return 'en'
	}
}

const translate = (
	key: string,
	options: Record<string, unknown> = {}
): string => {
	const { language, fallbackLng, resources: res, defaultNS } = i18nInstance

	let namespace = defaultNS
	let translationKey = key

	if (key.includes(':')) {
		const parts = key.split(':')
		namespace = parts[0]
		translationKey = parts[1]
	}

	const getNestedValue = (
		obj: Record<string, unknown>,
		path: string
	): string | undefined => {
		return path.split('.').reduce((current, key) => {
			return current &&
				typeof current === 'object' &&
				current !== null &&
				key in current
				? (current as Record<string, unknown>)[key]
				: undefined
		}, obj as unknown) as string | undefined
	}

	let translation = getNestedValue(res[language]?.[namespace], translationKey)

	if (translation === undefined && language !== fallbackLng) {
		translation = getNestedValue(res[fallbackLng]?.[namespace], translationKey)
	}

	if (translation === undefined) {
		return key
	}

	if (typeof translation === 'string' && options) {
		return translation.replace(/\{\{(\w+)\}\}/g, (match, variable) => {
			return options[variable] !== undefined ? String(options[variable]) : match
		})
	}

	return String(translation)
}

// Only records the choice: TranslationProvider switches once it has loaded.
const changeLanguage = (lng: string): void => {
	if (!availableLanguages.includes(lng)) return
	try {
		localStorage.setItem('altsendme-language', lng)
		unsavedLanguage = null
	} catch {
		unsavedLanguage = lng
	}
}

const i18nInstance: I18nInstance = {
	language: 'en',
	fallbackLng: 'en',
	resources,
	namespaces: ['common'],
	defaultNS: 'common',
	changeLanguage,
	t: translate,
}

const initI18n = async (): Promise<void> => {
	const language = resolveLanguage()
	try {
		await loadTranslations(language)
		i18nInstance.language = language
	} catch (error) {
		console.error('Failed to load translations:', error)
	}
}

/** Settles, and never rejects, once the first render can be translated. */
export const translationsReady = initI18n()

export default i18nInstance
