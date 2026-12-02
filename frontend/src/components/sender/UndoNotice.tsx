import { useTranslation } from '../../i18n/react-i18next-compat'
import { Button } from '../ui/button'

interface UndoNoticeProps {
	message: string
	onUndo: () => void
}

export function UndoNotice({ message, onUndo }: UndoNoticeProps) {
	const { t } = useTranslation()

	return (
		<div className="flex min-w-0 items-center justify-center gap-2 text-sm text-muted-foreground">
			<span role="status" className="truncate">
				{message}
			</span>
			<Button type="button" variant="outline" size="sm" onClick={onUndo}>
				{t('common:undo')}
			</Button>
		</div>
	)
}
