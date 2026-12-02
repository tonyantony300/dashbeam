import { ListRow } from '@/components/sections/ListRow'
import { useTranslation } from '../../../i18n'
import { useAppSettingStore } from '../../../store/app-setting'
import { Switch } from '../../ui/switch'

export function Notifications() {
	const { t } = useTranslation()
	const enabled = useAppSettingStore((state) => state.enableNotifications)
	const setEnabled = useAppSettingStore((state) => state.setEnableNotifications)
	const label = t('settings.general.notifications.label')

	return (
		<ListRow
			wrap
			title={label}
			subtitle={t('settings.general.notifications.description')}
			trailing={
				<Switch
					checked={enabled}
					onCheckedChange={setEnabled}
					aria-label={label}
				/>
			}
		/>
	)
}
