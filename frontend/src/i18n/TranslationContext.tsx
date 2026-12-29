import type React from 'react'
import { type ReactNode, useEffect, useState } from 'react'
import { TranslationContext } from './context'
import i18next, { loadTranslations, resolveLanguage } from './setup'

export const TranslationProvider: React.FC<{ children: ReactNode }> = ({
	children,
}) => {
	const [language, setLanguage] = useState(i18next.language)

	useEffect(() => {
		const handleLanguageChange = async () => {
			const newLang = resolveLanguage()
			if (newLang === language) return
			try {
				await loadTranslations(newLang)
			} catch (error) {
				console.error('Failed to load translations:', error)
				return
			}
			// Another language may have been picked while this one was loading.
			if (newLang !== resolveLanguage()) return
			// Don't persist: a detected language should keep following the OS.
			i18next.language = newLang
			setLanguage(newLang)
		}

		const handleStorageChange = (e: StorageEvent) => {
			if (e.key === 'altsendme-language') {
				void handleLanguageChange()
			}
		}

		window.addEventListener('languagechange', handleLanguageChange)
		window.addEventListener('storage', handleStorageChange)
		// The choice may have changed while the startup language was loading.
		void handleLanguageChange()

		return () => {
			window.removeEventListener('languagechange', handleLanguageChange)
			window.removeEventListener('storage', handleStorageChange)
		}
	}, [language])

	return (
		<TranslationContext.Provider
			value={{
				t: i18next.t,
				i18n: i18next,
			}}
		>
			{children}
		</TranslationContext.Provider>
	)
}

export default TranslationProvider
