import { ListRow } from '@/components/sections/ListRow'
import {
	Select,
	SelectItem,
	SelectPopup,
	SelectTrigger,
	SelectValue,
} from '@/components/ui/select'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { useTranslation } from '@/i18n'
import { useThemeStore } from '@/store'
import { type AppTheme, NAMED_THEMES, THEME_LABELS } from '@/types/app'

const BASIC = ['auto', 'light', 'dark'] as const
const basicKey = {
	auto: 'common:settingsScreen.themeSystem',
	light: 'common:settingsScreen.themeLight',
	dark: 'common:settingsScreen.themeDark',
} as const

/** Appearance rows: System / Light / Dark segments, plus the named themes in a select. */
export function ThemeSelectRadio() {
	const { activeTheme, themes, setTheme } = useThemeStore()
	const { t } = useTranslation()
	const named = NAMED_THEMES.filter((x) => themes.includes(x))
	const none = t('common:settingsScreen.themeNone')
	const isNamed = (named as readonly string[]).includes(activeTheme)

	return (
		<>
			<ListRow
				title={t('common:settingsScreen.theme')}
				trailing={
					<ToggleGroup
						aria-label={t('common:settingsScreen.theme')}
						value={isNamed ? [] : [activeTheme]}
						onValueChange={(v) => v[0] && setTheme(v[0] as AppTheme)}
						className="rounded-full bg-muted p-0.5"
					>
						{BASIC.map((x) => (
							<ToggleGroupItem
								key={x}
								value={x}
								className="rounded-full data-pressed:bg-background data-pressed:shadow-xs"
							>
								{t(basicKey[x])}
							</ToggleGroupItem>
						))}
					</ToggleGroup>
				}
			/>
			{named.length > 0 && (
				<ListRow
					title={t('common:settingsScreen.otherThemes')}
					trailing={
						<Select
							value={isNamed ? activeTheme : null}
							onValueChange={(v) => v && setTheme(v as AppTheme)}
						>
							<SelectTrigger
								size="sm"
								className="w-36"
								aria-label={t('common:settingsScreen.otherThemes')}
							>
								<SelectValue placeholder={none}>
									{(v: string | null) =>
										v ? THEME_LABELS[v as AppTheme] : none
									}
								</SelectValue>
							</SelectTrigger>
							<SelectPopup>
								{named.map((x) => (
									<SelectItem key={x} value={x}>
										{THEME_LABELS[x]}
									</SelectItem>
								))}
							</SelectPopup>
						</Select>
					}
				/>
			)}
		</>
	)
}
