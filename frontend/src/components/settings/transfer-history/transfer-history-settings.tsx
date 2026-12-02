import { useState } from 'react'
import { useTranslation } from '../../../i18n'
import { clearTransferHistory } from '../../../lib/transfer-history-api'
import { useAppSettingStore } from '../../../store/app-setting'
import {
	AlertDialog,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from '../../ui/alert-dialog'
import { Button } from '../../ui/button'
import { ListRow } from '@/components/sections/ListRow'
import { Switch } from '../../ui/switch'
import { toastManager } from '../../ui/toast'

export function TransferHistorySettings() {
	const { t } = useTranslation()
	const enabled = useAppSettingStore((state) => state.enableTransferHistory)
	const setEnabled = useAppSettingStore(
		(state) => state.setEnableTransferHistory
	)
	const [confirmClear, setConfirmClear] = useState(false)
	const [isClearing, setIsClearing] = useState(false)

	const handleClear = async () => {
		setIsClearing(true)
		try {
			await clearTransferHistory()
			setConfirmClear(false)
			toastManager.add({
				title: t('common:history.clearAllDone'),
				type: 'success',
			})
		} catch (error) {
			console.error(error)
			toastManager.add({
				title: t('common:history.clearAllFailed'),
				type: 'error',
			})
		} finally {
			setIsClearing(false)
		}
	}

	return (
		<>
			<ListRow
				wrap
				title={t('common:history.settings.toggle')}
				subtitle={t('common:history.settings.toggleHint')}
				trailing={
					<Switch
						aria-label={t('common:history.settings.toggle')}
						checked={enabled}
						onCheckedChange={setEnabled}
					/>
				}
			/>
			{/* Separate from the toggle: turning recording off is not deleting. */}
			<ListRow
				wrap
				title={t('common:history.clearAll')}
				subtitle={t('common:history.settings.description')}
				trailing={
					<Button
						variant="secondary"
						size="sm"
						onClick={() => setConfirmClear(true)}
					>
						{t('common:history.clearAll')}
					</Button>
				}
			/>
			<AlertDialog open={confirmClear} onOpenChange={setConfirmClear}>
				<AlertDialogContent>
					<AlertDialogHeader>
						<AlertDialogTitle>
							{t('common:history.clearAllConfirmTitle')}
						</AlertDialogTitle>
						<AlertDialogDescription>
							{t('common:history.clearAllConfirmBody')}
						</AlertDialogDescription>
					</AlertDialogHeader>
					<AlertDialogFooter>
						<Button
							variant="outline"
							onClick={() => setConfirmClear(false)}
							disabled={isClearing}
						>
							{t('common:cancel')}
						</Button>
						<Button
							variant="destructive"
							onClick={handleClear}
							disabled={isClearing}
						>
							{t('common:history.clearAll')}
						</Button>
					</AlertDialogFooter>
				</AlertDialogContent>
			</AlertDialog>
		</>
	)
}
