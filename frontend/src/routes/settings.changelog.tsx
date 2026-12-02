import MobileSettingSidebar from '../components/setting-sidebar/mobile-setting-sidebar'
import { Changelog } from '../components/settings/changelog'
import { useTranslation } from '../i18n'

export function SettingChangelogPage() {
	const { t } = useTranslation()
	return (
		<>
			<MobileSettingSidebar>
				{t('settings.navItems.changelog')}
			</MobileSettingSidebar>
			<Changelog />
		</>
	)
}
