import { ListRow } from '@/components/sections/ListRow'
import { useTranslation } from '../../../i18n'
import { LanguageSwitcher } from '../../LanguageSwitcher'

export function LanguageSelect() {
	const { t } = useTranslation()
	return (
		<ListRow
			title={t('settings.language.title')}
			trailing={<LanguageSwitcher className="w-40" />}
		/>
	)
}
