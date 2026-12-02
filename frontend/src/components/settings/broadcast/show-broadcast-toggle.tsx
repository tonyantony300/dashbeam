import { useTranslation } from '../../../i18n'
import { useAppSettingStore } from '../../../store/app-setting'
import { ListRow } from '@/components/sections/ListRow'
import { Switch } from '../../ui/switch'

export function ShowBroadcastToggle() {
	const { t } = useTranslation()
	const showBroadcastToggle = useAppSettingStore(
		(state) => state.showBroadcastToggle
	)
	const setShowBroadcastToggle = useAppSettingStore(
		(state) => state.setShowBroadcastToggle
	)

	return (
		<ListRow
			wrap
			title={t('settings.general.broadcast.showToggle.label')}
			subtitle={t('settings.general.broadcast.showToggle.description')}
			trailing={
				<Switch
					aria-label={t('settings.general.broadcast.showToggle.label')}
					checked={showBroadcastToggle}
					onCheckedChange={setShowBroadcastToggle}
				/>
			}
		/>
	)
}
