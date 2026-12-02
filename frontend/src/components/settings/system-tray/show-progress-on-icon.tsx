import { useTranslation } from '../../../i18n'
import { useAppSettingStore } from '../../../store/app-setting'
import { ListRow } from '@/components/sections/ListRow'
import { Switch } from '../../ui/switch'

export function ShowProgressOnIcon() {
	const { t } = useTranslation()
	const value = useAppSettingStore((r) => r.showProgressOnIcon)
	const toggle = useAppSettingStore((r) => r.toggleShowProgressOnIcon)

	return (
		<ListRow
			wrap
			title={t('settings.general.systembar.showProgressOnIcon.label')}
			subtitle={t('settings.general.systembar.showProgressOnIcon.description')}
			trailing={
				<Switch
					aria-label={t('settings.general.systembar.showProgressOnIcon.label')}
					checked={value}
					onCheckedChange={toggle}
				/>
			}
		/>
	)
}
